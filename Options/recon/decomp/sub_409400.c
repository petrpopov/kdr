// sub_409400 @ 0x409400
int __thiscall sub_409400(HWND *this)
{
  HWND v1; // esi
  LRESULT v2; // eax
  LRESULT v3; // eax

  v1 = *(this + 4);
  v2 = SendMessageA(v1, 0x147u, 0, 0);
  if ( v2 == -1 )
    return sub_406D90("system.video.device", -1);
  v3 = SendMessageA(v1, 0x150u, v2, 0);
  return sub_406D90("system.video.device", v3);
}

