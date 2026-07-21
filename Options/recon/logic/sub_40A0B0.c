// sub_40A0B0 @ 0x40a0b0   reasons: ["str:'system.video.driver'", "str:'system.video.width'"]
BOOL __thiscall sub_40A0B0(HWND *this)
{
  int v2; // esi
  WPARAM v3; // eax
  int v4; // eax
  WPARAM v5; // esi
  HWND v6; // esi
  LRESULT v7; // eax
  LRESULT v8; // eax
  int v9; // eax
  int v10; // eax
  LRESULT v11; // eax
  int v12; // eax
  int v13; // eax
  LRESULT v14; // eax
  int v15; // eax
  int v16; // eax
  int v17; // eax
  LRESULT v18; // eax
  int v19; // eax
  int v20; // eax
  int v21; // eax
  int v22; // eax
  int v23; // eax
  int v24; // eax
  int v25; // eax
  int v26; // eax
  LPARAM i; // esi
  int v28; // eax
  LPARAM j; // esi
  LPARAM k; // esi
  LPARAM m; // esi
  LPARAM v32; // eax
  int v33; // esi
  int v34; // eax
  WPARAM v36; // [esp-10h] [ebp-98h]
  WPARAM v37; // [esp-Ch] [ebp-94h]
  int v38; // [esp-Ch] [ebp-94h]
  int v39; // [esp-8h] [ebp-90h]
  int v40; // [esp-8h] [ebp-90h]
  WPARAM v41; // [esp-4h] [ebp-8Ch]
  int v42; // [esp-4h] [ebp-8Ch]
  int v43; // [esp-4h] [ebp-8Ch]
  int v44; // [esp-4h] [ebp-8Ch]
  int v45; // [esp+Ch] [ebp-7Ch]
  int v46; // [esp+10h] [ebp-78h] BYREF
  int v47; // [esp+14h] [ebp-74h] BYREF
  float v48; // [esp+18h] [ebp-70h]
  HWND hWnd; // [esp+1Ch] [ebp-6Ch]
  CHAR String[100]; // [esp+20h] [ebp-68h] BYREF

  SendMessageA(*(this + 3), 0x14Bu, 0, 0);
  hWnd = nullptr;
  if ( (dword_411144 - dword_411140) / 832 > 0 )
  {
    v2 = 0;
    do
    {
      SendMessageA(*(this + 3), 0x143u, 0, *(_DWORD *)(v2 + dword_411140));
      hWnd = (HWND)((char *)hWnd + 1);
      v2 += 832;
    }
    while ( (int)hWnd < (dword_411144 - dword_411140) / 832 );
  }
  sub_409860(0);
  v3 = sub_4067F0("system.video.driver");
  SendMessageA(*(this + 3), 0x14Eu, v3, 0);
  v4 = sub_4067F0("system.video.driver");
  sub_409860(v4);
  v45 = sub_4067F0("system.video.device");
  hWnd = *(this + 4);
  v5 = 0;
  v48 = COERCE_FLOAT(SendMessageA(hWnd, 0x146u, 0, 0));
  if ( SLODWORD(v48) <= 0 )
  {
LABEL_7:
    v6 = *(this + 4);
    v7 = SendMessageA(v6, 0x147u, 0, 0);
    if ( v7 == -1 )
      v8 = -1;
    else
      v8 = SendMessageA(v6, 0x150u, v7, 0);
    sub_406D90("system.video.device", v8);
  }
  else
  {
    while ( SendMessageA(hWnd, 0x150u, v5, 0) != v45 )
    {
      if ( (int)++v5 >= SLODWORD(v48) )
        goto LABEL_7;
    }
    SendMessageA(hWnd, 0x14Eu, v5, 0);
  }
  v41 = sub_4067F0("system.video.device");
  v9 = sub_4067F0("system.video.driver");
  sub_409C70(v9, v41);
  v42 = sub_4067F0("system.video.height");
  v10 = sub_4067F0("system.video.width");
  wsprintfA(String, "%dx%d", v10, v42);
  v11 = SendMessageA(*(this + 5), 0x14Cu, 0, (LPARAM)String);
  if ( v11 == -1 )
  {
    GetWindowTextA(*(this + 5), String, 100);
    sscanf(String, "%dx%d", &v46, &v47);
    sub_406D90("system.video.width", v46);
    sub_406D90("system.video.height", v47);
  }
  else
  {
    SendMessageA(*(this + 5), 0x14Eu, v11, 0);
    v43 = sub_4067F0("system.video.height");
    v39 = sub_4067F0("system.video.width");
    v37 = sub_4067F0("system.video.device");
    v12 = sub_4067F0("system.video.driver");
    sub_409540(v12, v37, v39, v43);
  }
  v13 = sub_4067F0("system.video.bpp");
  wsprintfA(String, "%d", v13);
  v14 = SendMessageA(*(this + 6), 0x14Cu, 0, (LPARAM)String);
  if ( v14 == -1 )
  {
    GetWindowTextA(*(this + 6), String, 100);
    v15 = atoi(String);
    sub_406D90("system.video.bpp", v15);
  }
  else
  {
    SendMessageA(*(this + 6), 0x14Eu, v14, 0);
    v44 = sub_4067F0("system.video.bpp");
    v40 = sub_4067F0("system.video.height");
    v38 = sub_4067F0("system.video.width");
    v36 = sub_4067F0("system.video.device");
    v16 = sub_4067F0("system.video.driver");
    sub_4099A0(v16, v36, v38, v40, v44);
  }
  v17 = sub_4067F0("system.video.freq");
  wsprintfA(String, "%d", v17);
  v18 = SendMessageA(*(this + 7), 0x14Cu, 0, (LPARAM)String);
  if ( v18 == -1 )
  {
    GetWindowTextA(*(this + 7), String, 100);
    v19 = atoi(String);
    sub_406D90("system.video.freq", v19);
  }
  else
  {
    SendMessageA(*(this + 7), 0x14Eu, v18, 0);
  }
  v20 = sub_4067F0("system.video.windowed");
  SendMessageA(*(this + 8), 0xF1u, v20 != 0, 0);
  v21 = sub_4067F0("system.video.reflection");
  SendMessageA(*(this + 10), 0xF1u, v21 != 0, 0);
  v22 = sub_4067F0("system.video.triple");
  SendMessageA(*(this + 11), 0xF1u, v22 != 0, 0);
  v23 = sub_4067F0("system.video.mipmap");
  SendMessageA(*(this + 12), 0xF1u, v23 != 0, 0);
  v24 = sub_4067F0("system.video.usecompressing");
  SendMessageA(*(this + 13), 0xF1u, v24 != 0, 0);
  v25 = sub_4067F0("system.video.tl_optimization");
  SendMessageA(*(this + 14), 0xF1u, v25 != 0, 0);
  v26 = sub_4067F0("system.video.lightmaps");
  SendMessageA(*(this + 15), 0xF1u, v26 != 0, 0);
  SendMessageA(*(this + 16), 0x407u, 0, 0);
  SendMessageA(*(this + 16), 0x408u, 0, 10);
  SendMessageA(*(this + 16), 0x415u, 0, 1);
  for ( i = 0; i < 10; ++i )
    SendMessageA(*(this + 16), 0x404u, 0, i);
  v28 = sub_4067F0("system.video.texquality");
  SendMessageA(*(this + 16), 0x405u, 1u, 10 - v28);
  SendMessageA(*(this + 17), 0x407u, 0, 0);
  SendMessageA(*(this + 17), 0x408u, 0, 100);
  SendMessageA(*(this + 17), 0x415u, 0, 1);
  for ( j = 0; j <= 100; j += 10 )
    SendMessageA(*(this + 17), 0x404u, 0, j);
  v48 = sub_4066C0("system.video.gamma");
  SendMessageA(*(this + 17), 0x405u, 1u, (int)(float)(v48 * 10.0));
  SendMessageA(*(this + 18), 0x407u, 0, 0);
  SendMessageA(*(this + 18), 0x408u, 0, 100);
  SendMessageA(*(this + 18), 0x415u, 0, 1);
  for ( k = 0; k <= 100; k += 10 )
    SendMessageA(*(this + 18), 0x404u, 0, k);
  v48 = sub_4066C0("system.video.effectsquality");
  SendMessageA(*(this + 18), 0x405u, 1u, (int)(float)(v48 * 100.0));
  SendMessageA(*(this + 19), 0x407u, 0, 0);
  SendMessageA(*(this + 19), 0x408u, 0, 6);
  SendMessageA(*(this + 19), 0x415u, 0, 1);
  for ( m = 0; m <= 6; ++m )
    SendMessageA(*(this + 19), 0x404u, 0, m);
  v32 = sub_4067F0("system.video.shadowquality");
  SendMessageA(*(this + 19), 0x405u, 1u, v32);
  v33 = sub_4067F0("system.video.intel");
  v34 = sub_4067F0("system.video.intel");
  SendMessageA(*(this + 9), 0xF1u, v34 != 0, 0);
  return EnableWindow(*(this + 19), v33 == 0);
}

