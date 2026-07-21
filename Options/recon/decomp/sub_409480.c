// sub_409480 @ 0x409480
int __thiscall sub_409480(HWND *this)
{
  int v1; // eax
  CHAR String[100]; // [esp+0h] [ebp-68h] BYREF

  GetWindowTextA(*(this + 7), String, 100);
  v1 = atoi(String);
  return sub_406D90("system.video.freq", v1);
}

