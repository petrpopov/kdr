// sub_409160 @ 0x409160
int __thiscall sub_409160(HWND *this, int a2, HWND a3)
{
  HWND v4; // eax
  LRESULT v5; // eax
  HWND v6; // eax
  LRESULT v7; // eax
  HWND v8; // eax
  LRESULT v9; // eax
  HWND v10; // eax
  LRESULT v11; // eax

  v4 = *(this + 16);
  if ( a3 == v4 )
  {
    v5 = SendMessageA(v4, 0x400u, 0, 0);
    sub_406D90("system.video.texquality", 10 - v5);
  }
  v6 = *(this + 17);
  if ( a3 == v6 )
  {
    v7 = SendMessageA(v6, 0x400u, 0, 0);
    sub_406F50("system.video.gamma", (float)v7 * 0.1);
  }
  v8 = *(this + 18);
  if ( a3 == v8 )
  {
    v9 = SendMessageA(v8, 0x400u, 0, 0);
    sub_406F50("system.video.effectsquality", (float)v9 * 0.0099999998);
  }
  v10 = *(this + 19);
  if ( a3 == v10 )
  {
    v11 = SendMessageA(v10, 0x400u, 0, 0);
    sub_406D90("system.video.shadowquality", v11);
  }
  return 0;
}

