# Minimal pure-PyTorch BasicVSR++ (mmedit 0.x BasicVSRPlusPlus); modulated DCN via torchvision.ops.deform_conv2d.
import torch
import torch.nn as nn
import torch.nn.functional as F
from torchvision.ops import deform_conv2d
from rbvsr_net import SPyNet, ResidualBlocksWithInputConv, PixelShufflePack, flow_warp


class SecondOrderDeformableAlignment(nn.Module):
    def __init__(self, cin, cout, k=3, padding=1, deform_groups=16, max_residue_magnitude=10):
        super().__init__()
        self.out_channels, self.deform_groups, self.padding = cout, deform_groups, padding
        self.max_residue_magnitude = max_residue_magnitude
        self.weight = nn.Parameter(torch.empty(cout, cin, k, k))
        self.bias = nn.Parameter(torch.empty(cout))
        self.conv_offset = nn.Sequential(
            nn.Conv2d(3 * cout + 4, cout, 3, 1, 1), nn.LeakyReLU(0.1, inplace=True),
            nn.Conv2d(cout, cout, 3, 1, 1), nn.LeakyReLU(0.1, inplace=True),
            nn.Conv2d(cout, cout, 3, 1, 1), nn.LeakyReLU(0.1, inplace=True),
            nn.Conv2d(cout, 27 * deform_groups, 3, 1, 1))

    def forward(self, x, extra_feat, flow_1, flow_2):
        out = self.conv_offset(torch.cat([extra_feat, flow_1, flow_2], 1))
        o1, o2, mask = torch.chunk(out, 3, dim=1)
        offset = self.max_residue_magnitude * torch.tanh(torch.cat((o1, o2), 1))
        offset_1, offset_2 = torch.chunk(offset, 2, dim=1)
        offset_1 = offset_1 + flow_1.flip(1).repeat(1, offset_1.size(1) // 2, 1, 1)
        offset_2 = offset_2 + flow_2.flip(1).repeat(1, offset_2.size(1) // 2, 1, 1)
        offset = torch.cat([offset_1, offset_2], 1)
        mask = torch.sigmoid(mask)
        return deform_conv2d(x, offset, self.weight, self.bias, padding=self.padding, mask=mask)


class BasicVSRPlusPlus(nn.Module):
    def __init__(self, mid=64, num_blocks=7, max_residue_magnitude=10, is_low_res_input=True):
        super().__init__()
        self.mid_channels = mid
        self.is_low_res_input = is_low_res_input
        self.spynet = SPyNet()
        if is_low_res_input:
            self.feat_extract = ResidualBlocksWithInputConv(3, mid, 5)
        else:
            self.feat_extract = nn.Sequential(
                nn.Conv2d(3, mid, 3, 2, 1), nn.LeakyReLU(0.1, inplace=True),
                nn.Conv2d(mid, mid, 3, 2, 1), nn.LeakyReLU(0.1, inplace=True),
                ResidualBlocksWithInputConv(mid, mid, 5))
        self.deform_align = nn.ModuleDict()
        self.backbone = nn.ModuleDict()
        for i, m in enumerate(['backward_1', 'forward_1', 'backward_2', 'forward_2']):
            self.deform_align[m] = SecondOrderDeformableAlignment(2 * mid, mid, 3, padding=1, deform_groups=16,
                                                                  max_residue_magnitude=max_residue_magnitude)
            self.backbone[m] = ResidualBlocksWithInputConv((2 + i) * mid, mid, num_blocks)
        self.reconstruction = ResidualBlocksWithInputConv(5 * mid, mid, 5)
        self.upsample1 = PixelShufflePack(mid, mid, 2)
        self.upsample2 = PixelShufflePack(mid, 64, 2)
        self.conv_hr = nn.Conv2d(64, 64, 3, 1, 1)
        self.conv_last = nn.Conv2d(64, 3, 3, 1, 1)
        self.lrelu = nn.LeakyReLU(0.1, inplace=True)

    def propagate(self, feats, flows, module_name):
        n, t, _, h, w = flows.size()
        frame_idx = range(0, t + 1)
        flow_idx = range(-1, t)
        mapping_idx = list(range(0, len(feats['spatial'])))
        mapping_idx += mapping_idx[::-1]
        if 'backward' in module_name:
            frame_idx = frame_idx[::-1]
            flow_idx = frame_idx
        feat_prop = flows.new_zeros(n, self.mid_channels, h, w)
        for i, idx in enumerate(frame_idx):
            feat_current = feats['spatial'][mapping_idx[idx]]
            if i > 0:
                flow_n1 = flows[:, flow_idx[i]]
                cond_n1 = flow_warp(feat_prop, flow_n1.permute(0, 2, 3, 1))
                feat_n2 = torch.zeros_like(feat_prop)
                flow_n2 = torch.zeros_like(flow_n1)
                cond_n2 = torch.zeros_like(cond_n1)
                if i > 1:
                    feat_n2 = feats[module_name][-2]
                    flow_n2 = flows[:, flow_idx[i - 1]]
                    flow_n2 = flow_n1 + flow_warp(flow_n2, flow_n1.permute(0, 2, 3, 1))
                    cond_n2 = flow_warp(feat_n2, flow_n2.permute(0, 2, 3, 1))
                cond = torch.cat([cond_n1, feat_current, cond_n2], 1)
                feat_prop = torch.cat([feat_prop, feat_n2], 1)
                feat_prop = self.deform_align[module_name](feat_prop, cond, flow_n1, flow_n2)
            feat = [feat_current] + [feats[k][idx] for k in feats if k not in ['spatial', module_name]] + [feat_prop]
            feat_prop = feat_prop + self.backbone[module_name](torch.cat(feat, 1))
            feats[module_name].append(feat_prop)
        if 'backward' in module_name:
            feats[module_name] = feats[module_name][::-1]
        return feats

    def forward(self, lqs, on_frame):
        n, t, c, h, w = lqs.size()
        if self.is_low_res_input:
            lqs_ds = lqs
        else:
            lqs_ds = F.interpolate(lqs.view(-1, c, h, w), scale_factor=0.25, mode='bicubic').view(n, t, c, h // 4, w // 4)
        feats = {'spatial': [self.feat_extract(lqs[:, i]) for i in range(t)]}
        hh, ww = lqs_ds.shape[3:]
        l1 = lqs_ds[:, :-1].reshape(-1, c, hh, ww)
        l2 = lqs_ds[:, 1:].reshape(-1, c, hh, ww)
        fb, ff = [], []
        for s in range(0, l1.size(0), 8):
            fb.append(self.spynet(l1[s:s + 8], l2[s:s + 8]))
            ff.append(self.spynet(l2[s:s + 8], l1[s:s + 8]))
        flows_backward = torch.cat(fb).view(n, t - 1, 2, hh, ww)
        flows_forward = torch.cat(ff).view(n, t - 1, 2, hh, ww)
        for it in [1, 2]:
            for d in ['backward', 'forward']:
                m = f'{d}_{it}'
                feats[m] = []
                feats = self.propagate(feats, flows_backward if d == 'backward' else flows_forward, m)
        for i in range(t):
            hr = torch.cat([feats['spatial'][i]] + [feats[k][i] for k in feats if k != 'spatial'], 1)
            for k in feats:
                feats[k][i] = None
            hr = self.reconstruction(hr)
            hr = self.lrelu(self.upsample1(hr))
            hr = self.lrelu(self.upsample2(hr))
            hr = self.lrelu(self.conv_hr(hr))
            hr = self.conv_last(hr)
            if self.is_low_res_input:
                hr = hr + F.interpolate(lqs[:, i], scale_factor=4, mode='bilinear', align_corners=False)
            else:
                hr = hr + lqs[:, i]
            on_frame(i, hr)


def load_bvsrpp(path, mid, nb, low_res):
    sd = torch.load(path, map_location='cpu', weights_only=False)['state_dict']
    g = {k[len('generator.'):]: v for k, v in sd.items() if k.startswith('generator.')}
    m = BasicVSRPlusPlus(mid, nb, is_low_res_input=low_res)
    m.load_state_dict(g, strict=True)
    m.train(False)
    return m
