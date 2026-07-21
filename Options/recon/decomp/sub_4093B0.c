// sub_4093B0 @ 0x4093b0
int __thiscall sub_4093B0(HWND *this)
{
  int v1; // eax
  CHAR String[100]; // [esp+0h] [ebp-68h] BYREF

  GetWindowTextA(*(this + 6), String, 100);
  v1 = atoi(String);
  return sub_406D90("system.video.bpp", v1);
}

