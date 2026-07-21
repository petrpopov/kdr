// sub_405090 @ 0x405090
int __thiscall sub_405090(HWND *this, int a2, HWND a3)
{
  HWND v4; // eax
  LRESULT v5; // eax
  HWND v6; // eax
  LRESULT v7; // eax

  v4 = *(this + 3);
  if ( a3 == v4 )
  {
    v5 = SendMessageA(v4, 0x400u, 0, 0);
    sub_406F50("game.anispeed", (float)((float)v5 * 0.1) + 1.0);
  }
  v6 = *(this + 4);
  if ( a3 == v6 )
  {
    v7 = SendMessageA(v6, 0x400u, 0, 0);
    sub_406F50("game.camera_speed", (float)((float)v7 * 0.1) + 0.2);
  }
  return 0;
}

