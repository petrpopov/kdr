// sub_404EA0 @ 0x404ea0
int __thiscall sub_404EA0(HWND *this, unsigned int a2, int a3)
{
  LRESULT v3; // eax
  int result; // eax
  LRESULT v5; // eax
  LRESULT v6; // eax
  LRESULT v7; // eax
  LRESULT v8; // eax
  LRESULT v9; // eax
  LRESULT v10; // eax
  LRESULT v11; // eax
  LRESULT v12; // eax

  if ( HIWORD(a2) != 0 )
  {
    if ( HIWORD(a2) == 1 && (_WORD)a2 == 1019 )
    {
      v3 = SendMessageA(*(this + 13), 0x147u, 0, 0);
      sub_406D90("game.type", v3);
      return 0;
    }
    else
    {
      return 0;
    }
  }
  else
  {
    switch ( (__int16)a2 )
    {
      case 1013:
        v9 = SendMessageA(*(this + 9), 0xF0u, 0, 0);
        sub_406D90("game.mark_exit_zone", v9 == 1);
        result = 0;
        break;
      case 1014:
        v11 = SendMessageA(*(this + 11), 0xF0u, 0, 0);
        sub_406D90("game.marks_on_walls", v11 == 1);
        result = 0;
        break;
      case 1017:
        v10 = SendMessageA(*(this + 10), 0xF0u, 0, 0);
        sub_406D90("game.mark_wave_front", v10 == 1);
        result = 0;
        break;
      case 1018:
        v12 = SendMessageA(*(this + 12), 0xF0u, 0, 0);
        sub_406D90("game.helper", v12 == 1);
        return 0;
      case 1020:
        v5 = SendMessageA(*(this + 5), 0xF0u, 0, 0);
        sub_406D90("game.environment", v5 == 1);
        result = 0;
        break;
      case 1021:
        v6 = SendMessageA(*(this + 6), 0xF0u, 0, 0);
        sub_406D90("game.dynamic_lights", v6 == 1);
        result = 0;
        break;
      case 1022:
        v7 = SendMessageA(*(this + 7), 0xF0u, 0, 0);
        sub_406D90("game.mark_path", v7 == 1);
        result = 0;
        break;
      case 1023:
        v8 = SendMessageA(*(this + 8), 0xF0u, 0, 0);
        sub_406D90("game.mark_lands", v8 == 1);
        result = 0;
        break;
      default:
        return 0;
    }
  }
  return result;
}

