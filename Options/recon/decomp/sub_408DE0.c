// sub_408DE0 @ 0x408de0
int __thiscall sub_408DE0(HWND *this, unsigned int a2, int a3)
{
  LRESULT v4; // eax
  int result; // eax
  LRESULT v6; // eax
  LRESULT v7; // eax
  LRESULT v8; // eax
  BOOL v9; // esi
  signed int v10; // [esp-10h] [ebp-88h]
  int v11; // [esp-Ch] [ebp-84h]
  int v12; // [esp-Ch] [ebp-84h]
  int v13; // [esp-8h] [ebp-80h]
  int v14; // [esp-8h] [ebp-80h]
  WPARAM v15; // [esp-4h] [ebp-7Ch]
  int v16; // [esp-4h] [ebp-7Ch]
  int v17; // [esp-4h] [ebp-7Ch]
  BOOL v18; // [esp-4h] [ebp-7Ch]
  BOOL v19; // [esp-4h] [ebp-7Ch]
  BOOL v20; // [esp-4h] [ebp-7Ch]
  int v21; // [esp-4h] [ebp-7Ch]
  BOOL v22; // [esp-4h] [ebp-7Ch]
  BOOL v23; // [esp-4h] [ebp-7Ch]
  BOOL v24; // [esp-4h] [ebp-7Ch]
  int v25; // [esp+8h] [ebp-70h] BYREF
  int v26; // [esp+Ch] [ebp-6Ch] BYREF
  CHAR String[100]; // [esp+10h] [ebp-68h] BYREF

  if ( HIWORD(a2) != 0 )
  {
    if ( HIWORD(a2) == 1 )
    {
      switch ( (__int16)a2 )
      {
        case 1004:
          v4 = SendMessageA(*(this + 3), 0x147u, 0, 0);
          sub_409860(v4);
          sub_409450(this);
          goto LABEL_5;
        case 1005:
          goto LABEL_8;
        case 1006:
          GetWindowTextA(*(this + 5), String, 100);
          sscanf(String, "%dx%d", &v26, &v25);
          GetWindowTextA(*(this + 6), String, 100);
          v17 = atoi(String);
          v14 = v25;
          v12 = v26;
          v10 = sub_408CB0(*(this + 4));
          v8 = SendMessageA(*(this + 3), 0x147u, 0, 0);
          sub_4099A0(this, v8, v10, v12, v14, v17);
          goto LABEL_7;
        case 1007:
          v15 = sub_408CB0(*(this + 4));
          v6 = SendMessageA(*(this + 3), 0x147u, 0, 0);
          sub_409C70(v6, v15);
LABEL_5:
          sub_409400(this);
          break;
        case 1008:
          GetWindowTextA(*(this + 5), String, 100);
          sscanf(String, "%dx%d", &v26, &v25);
          v16 = v25;
          v13 = v26;
          v11 = sub_408CB0(*(this + 4));
          v7 = SendMessageA(*(this + 3), 0x147u, 0, 0);
          sub_409540(this, v7, v11, v13, v16);
          break;
        default:
          return 0;
      }
      sub_4094D0(this);
LABEL_7:
      sub_4093B0(this);
LABEL_8:
      sub_409480(this);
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
      case 1009:
        v18 = SendMessageA(*(this + 8), 0xF0u, 0, 0) == 1;
        sub_406D90("system.video.windowed", v18);
        return 0;
      case 1010:
        v21 = (SendMessageA(*(this + 12), 0xF0u, 0, 0) != 1) - 1;
        sub_406D90("system.video.mipmap", v21);
        return 0;
      case 1011:
        v20 = SendMessageA(*(this + 11), 0xF0u, 0, 0) == 1;
        sub_406D90("system.video.triple", v20);
        return 0;
      case 1012:
        v22 = SendMessageA(*(this + 13), 0xF0u, 0, 0) == 1;
        sub_406D90("system.video.usecompressing", v22);
        return 0;
      case 1013:
        v23 = SendMessageA(*(this + 14), 0xF0u, 0, 0) == 1;
        sub_406D90("system.video.tl_optimization", v23);
        return 0;
      case 1015:
        v24 = SendMessageA(*(this + 15), 0xF0u, 0, 0) == 1;
        sub_406D90("system.video.lightmaps", v24);
        return 0;
      case 1019:
        v19 = SendMessageA(*(this + 10), 0xF0u, 0, 0) == 1;
        sub_406D90("system.video.reflection", v19);
        return 0;
      case 1020:
        v9 = SendMessageA(*(this + 9), 0xF0u, 0, 0) == 1;
        sub_406D90("system.video.intel", v9);
        EnableWindow(*(this + 19), !v9);
        if ( !v9 )
          return 0;
        sub_406D90("game.environment", 0);
        sub_406D90("game.marks_on_walls", 0);
        sub_406D90("game.dynamic_lights", 0);
        sub_406D90("system.video.shadowquality", 0);
        result = 0;
        break;
      default:
        return 0;
    }
  }
  return result;
}

