# Minimal pure-PyTorch RealBasicVSR (mmedit 0.x RealBasicVSRNet) — loads official weights strictly.
import torch
import torch.nn as nn
import torch.nn.functional as F


def flow_warp(x, flow, interpolation='bilinear', padding_mode='zeros', align_corners=True):
    _, _, h, w = x.size()
    gy, gx = torch.meshgrid(torch.arange(0, h, device=flow.device, dtype=x.dtype),
                            torch.arange(0, w, device=flow.device, dtype=x.dtype), indexing='ij')
    grid = torch.stack((gx, gy), 2)
    gf = grid + flow
    gfx = 2.0 * gf[..., 0] / max(w - 1, 1) - 1.0
    gfy = 2.0 * gf[..., 1] / max(h - 1, 1) - 1.0
    return F.grid_sample(x, torch.stack((gfx, gfy), dim=3), mode=interpolation,
                         padding_mode=padding_mode, align_corners=align_corners)


class ResidualBlockNoBN(nn.Module):
    def __init__(self, c=64):
        super().__init__()
        self.conv1 = nn.Conv2d(c, c, 3, 1, 1)
        self.conv2 = nn.Conv2d(c, c, 3, 1, 1)
        self.relu = nn.ReLU(inplace=True)

    def forward(self, x):
        return x + self.conv2(self.relu(self.conv1(x)))


class ResidualBlocksWithInputConv(nn.Module):
    def __init__(self, cin, cout=64, n=30):
        super().__init__()
        self.main = nn.Sequential(nn.Conv2d(cin, cout, 3, 1, 1), nn.LeakyReLU(0.1, inplace=True),
                                  nn.Sequential(*[ResidualBlockNoBN(cout) for _ in range(n)]))

    def forward(self, x):
        return self.main(x)


class ConvModule(nn.Module):  # mmcv ConvModule with norm=None: .conv + optional act
    def __init__(self, cin, cout, act=True):
        super().__init__()
        self.conv = nn.Conv2d(cin, cout, 7, 1, 3)
        self.act = act

    def forward(self, x):
        x = self.conv(x)
        return F.relu(x) if self.act else x


class SPyNetBasicModule(nn.Module):
    def __init__(self):
        super().__init__()
        self.basic_module = nn.Sequential(ConvModule(8, 32), ConvModule(32, 64), ConvModule(64, 32),
                                          ConvModule(32, 16), ConvModule(16, 2, act=False))

    def forward(self, x):
        return self.basic_module(x)


class SPyNet(nn.Module):
    def __init__(self):
        super().__init__()
        self.basic_module = nn.ModuleList([SPyNetBasicModule() for _ in range(6)])
        self.register_buffer('mean', torch.Tensor([0.485, 0.456, 0.406]).view(1, 3, 1, 1))
        self.register_buffer('std', torch.Tensor([0.229, 0.224, 0.225]).view(1, 3, 1, 1))

    def compute_flow(self, ref, supp):
        n, _, h, w = ref.size()
        ref = [(ref - self.mean) / self.std]
        supp = [(supp - self.mean) / self.std]
        for _ in range(5):
            ref.append(F.avg_pool2d(ref[-1], 2, 2, count_include_pad=False))
            supp.append(F.avg_pool2d(supp[-1], 2, 2, count_include_pad=False))
        ref, supp = ref[::-1], supp[::-1]
        flow = ref[0].new_zeros(n, 2, h // 32, w // 32)
        for level in range(len(ref)):
            flow_up = flow if level == 0 else F.interpolate(flow, scale_factor=2, mode='bilinear',
                                                            align_corners=True) * 2.0
            flow = flow_up + self.basic_module[level](torch.cat([
                ref[level], flow_warp(supp[level], flow_up.permute(0, 2, 3, 1), padding_mode='border'),
                flow_up], 1))
        return flow

    def forward(self, ref, supp):
        h, w = ref.shape[2:4]
        w_up = w if w % 32 == 0 else 32 * (w // 32 + 1)
        h_up = h if h % 32 == 0 else 32 * (h // 32 + 1)
        ref = F.interpolate(ref, size=(h_up, w_up), mode='bilinear', align_corners=False)
        supp = F.interpolate(supp, size=(h_up, w_up), mode='bilinear', align_corners=False)
        flow = F.interpolate(self.compute_flow(ref, supp), size=(h, w), mode='bilinear', align_corners=False)
        flow[:, 0] *= float(w) / float(w_up)
        flow[:, 1] *= float(h) / float(h_up)
        return flow


class PixelShufflePack(nn.Module):
    def __init__(self, cin, cout, s):
        super().__init__()
        self.s = s
        self.upsample_conv = nn.Conv2d(cin, cout * s * s, 3, padding=1)

    def forward(self, x):
        return F.pixel_shuffle(self.upsample_conv(x), self.s)


class BasicVSRNet(nn.Module):
    def __init__(self, mid=64, num_blocks=20):
        super().__init__()
        self.mid = mid
        self.spynet = SPyNet()
        self.backward_resblocks = ResidualBlocksWithInputConv(mid + 3, mid, num_blocks)
        self.forward_resblocks = ResidualBlocksWithInputConv(mid + 3, mid, num_blocks)
        self.fusion = nn.Conv2d(mid * 2, mid, 1, 1, 0)
        self.upsample1 = PixelShufflePack(mid, mid, 2)
        self.upsample2 = PixelShufflePack(mid, 64, 2)
        self.conv_hr = nn.Conv2d(64, 64, 3, 1, 1)
        self.conv_last = nn.Conv2d(64, 3, 3, 1, 1)
        self.lrelu = nn.LeakyReLU(0.1, inplace=True)

    def forward(self, lrs, on_frame):
        """lrs: (1,t,3,h,w). on_frame(i, out(1,3,4h,4w)) is called in order; HR list is not kept."""
        n, t, c, h, w = lrs.size()
        l1 = lrs[:, :-1].reshape(-1, c, h, w)
        l2 = lrs[:, 1:].reshape(-1, c, h, w)
        fb, ff = [], []
        for s in range(0, l1.size(0), 8):  # flows in small batches to bound memory
            fb.append(self.spynet(l1[s:s + 8], l2[s:s + 8]))
            ff.append(self.spynet(l2[s:s + 8], l1[s:s + 8]))
        flows_backward = torch.cat(fb).view(n, t - 1, 2, h, w)
        flows_forward = torch.cat(ff).view(n, t - 1, 2, h, w)
        outputs = [None] * t
        feat = lrs.new_zeros(n, self.mid, h, w)
        for i in range(t - 1, -1, -1):
            if i < t - 1:
                feat = flow_warp(feat, flows_backward[:, i].permute(0, 2, 3, 1))
            feat = self.backward_resblocks(torch.cat([lrs[:, i], feat], 1))
            outputs[i] = feat
        feat = torch.zeros_like(feat)
        for i in range(t):
            cur = lrs[:, i]
            if i > 0:
                feat = flow_warp(feat, flows_forward[:, i - 1].permute(0, 2, 3, 1))
            feat = self.forward_resblocks(torch.cat([cur, feat], 1))
            out = self.lrelu(self.fusion(torch.cat([outputs[i], feat], 1)))
            outputs[i] = None
            out = self.lrelu(self.upsample1(out))
            out = self.lrelu(self.upsample2(out))
            out = self.lrelu(self.conv_hr(out))
            out = self.conv_last(out)
            out = out + F.interpolate(cur, scale_factor=4, mode='bilinear', align_corners=False)
            on_frame(i, out)


class RealBasicVSRNet(nn.Module):
    def __init__(self, mid=64, num_propagation_blocks=20, num_cleaning_blocks=20, dynamic_refine_thres=255):
        super().__init__()
        self.thres = dynamic_refine_thres / 255.
        self.image_cleaning = nn.Sequential(ResidualBlocksWithInputConv(3, mid, num_cleaning_blocks),
                                            nn.Conv2d(mid, 3, 3, 1, 1))
        self.basicvsr = BasicVSRNet(mid, num_propagation_blocks)

    def clean(self, lqs):
        # official is_sequential_cleaning=True path
        t = lqs.size(1)
        for _ in range(3):
            res = []
            for i in range(t):
                r = self.image_cleaning(lqs[:, i])
                lqs[:, i] += r
                res.append(r)
            if torch.mean(torch.abs(torch.stack(res, 1))) < self.thres:
                break
        return lqs

    def forward(self, lqs, on_frame):
        lqs = self.clean(lqs)
        self.basicvsr(lqs, on_frame)


def load_realbasicvsr(path, key='generator_ema', thres=255):
    sd = torch.load(path, map_location='cpu', weights_only=False)['state_dict']
    pre = key + '.'
    g = {k[len(pre):]: v for k, v in sd.items() if k.startswith(pre)}
    m = RealBasicVSRNet(dynamic_refine_thres=thres)
    m.load_state_dict(g, strict=True)  # strict: every key and shape must match
    m.train(False)
    return m
