// sub_405300 @ 0x405300
BOOL __thiscall sub_405300(HWND *this)
{
  LPARAM i; // esi
  LPARAM j; // esi
  int v4; // eax
  int v5; // eax
  int v6; // eax
  int v7; // eax
  int v8; // eax
  int v9; // eax
  int v10; // eax
  int v11; // eax
  WPARAM v12; // eax
  BOOL v13; // ebx
  float v15; // [esp+Ch] [ebp-4h]
  float v16; // [esp+Ch] [ebp-4h]

  SendMessageA(*(this + 3), 0x407u, 0, 0);
  SendMessageA(*(this + 3), 0x408u, 0, 30);
  SendMessageA(*(this + 3), 0x415u, 0, 1);
  for ( i = 0; i <= 30; i += 10 )
    SendMessageA(*(this + 3), 0x404u, 0, i);
  v15 = sub_4066C0("game.anispeed");
  SendMessageA(*(this + 3), 0x405u, 1u, 10 * (int)(float)(v15 - 1.0));
  SendMessageA(*(this + 4), 0x407u, 0, 0);
  SendMessageA(*(this + 4), 0x408u, 0, 48);
  SendMessageA(*(this + 4), 0x415u, 0, 1);
  for ( j = 8; j <= 48; j += 10 )
    SendMessageA(*(this + 4), 0x404u, 0, j);
  v16 = sub_4066C0("game.camera_speed");
  SendMessageA(*(this + 4), 0x405u, 1u, (int)(float)((float)(v16 - 0.2) * 10.0));
  v4 = sub_4067F0("game.environment");
  SendMessageA(*(this + 5), 0xF1u, v4 != 0, 0);
  v5 = sub_4067F0("game.dynamic_lights");
  SendMessageA(*(this + 6), 0xF1u, v5 != 0, 0);
  v6 = sub_4067F0("game.mark_path");
  SendMessageA(*(this + 7), 0xF1u, v6 != 0, 0);
  v7 = sub_4067F0("game.mark_lands");
  SendMessageA(*(this + 8), 0xF1u, v7 != 0, 0);
  v8 = sub_4067F0("game.mark_exit_zone");
  SendMessageA(*(this + 9), 0xF1u, v8 != 0, 0);
  v9 = sub_4067F0("game.mark_wave_front");
  SendMessageA(*(this + 10), 0xF1u, v9 != 0, 0);
  v10 = sub_4067F0("game.marks_on_walls");
  SendMessageA(*(this + 11), 0xF1u, v10 != 0, 0);
  v11 = sub_4067F0("game.helper");
  SendMessageA(*(this + 12), 0xF1u, v11 != 0, 0);
  v12 = sub_4067F0("game.type");
  SendMessageA(*(this + 13), 0x14Eu, v12, 0);
  v13 = sub_4067F0("system.video.intel") == 0;
  EnableWindow(*(this + 5), v13);
  EnableWindow(*(this + 6), v13);
  return EnableWindow(*(this + 11), v13);
}

