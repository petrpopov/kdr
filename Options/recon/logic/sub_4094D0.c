// sub_4094D0 @ 0x4094d0   reasons: ["str:'system.video.width'"]
int __thiscall sub_4094D0(HWND *this)
{
  int v2; // [esp+0h] [ebp-70h] BYREF
  int v3; // [esp+4h] [ebp-6Ch] BYREF
  CHAR String[100]; // [esp+8h] [ebp-68h] BYREF

  GetWindowTextA(*(this + 5), String, 100);
  sscanf(String, "%dx%d", &v2, &v3);
  sub_406D90("system.video.width", v2);
  return sub_406D90("system.video.height", v3);
}

