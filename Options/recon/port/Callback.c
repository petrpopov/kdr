// Callback @ 0x403d40   reasons: ['imp:EnumDisplaySettingsA']
BOOL __stdcall Callback(GUID *a1, LPSTR a2, LPSTR a3, LPVOID a4, HMONITOR a5)
{
  int v5; // eax
  int v6; // eax
  int v7; // ecx
  GUID *v9[5]; // [esp+Ch] [ebp-408h] BYREF
  int v10; // [esp+20h] [ebp-3F4h] BYREF
  LPVOID lpDD; // [esp+24h] [ebp-3F0h] BYREF
  DEVMODEA DevMode; // [esp+28h] [ebp-3ECh] BYREF
  _BYTE v13[12]; // [esp+C4h] [ebp-350h] BYREF
  _BYTE v14[12]; // [esp+D0h] [ebp-344h] BYREF
  GUID v15; // [esp+DCh] [ebp-338h]
  char v16; // [esp+ECh] [ebp-328h]
  _DWORD v17[95]; // [esp+F0h] [ebp-324h] BYREF
  int v18[95]; // [esp+26Ch] [ebp-1A8h] BYREF
  int v19; // [esp+3E8h] [ebp-2Ch] BYREF
  int v20; // [esp+3ECh] [ebp-28h]
  int v21; // [esp+3F0h] [ebp-24h]
  int v22; // [esp+3F4h] [ebp-20h]
  int v23; // [esp+3F8h] [ebp-1Ch] BYREF
  int v24; // [esp+3FCh] [ebp-18h]
  int v25; // [esp+400h] [ebp-14h]
  int v26; // [esp+410h] [ebp-4h]

  v9[4] = a1;
  _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(v13);
  v26 = 0;
  _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(v14);
  v20 = 0;
  v21 = 0;
  v22 = 0;
  v23 = 0;
  v24 = 0;
  v25 = 0;
  v26 = 1;
  lpDD = nullptr;
  v10 = 0;
  _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::operator=(v13, a2);
  _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::operator=(v14, a3);
  if ( DirectDrawCreateEx(a1, &lpDD, &iid, nullptr) >= 0 )
  {
    if ( a1 != nullptr )
    {
      v15 = *a1;
      v16 = 0;
    }
    else
    {
      v16 = 1;
    }
    v17[0] = 380;
    v18[0] = 380;
    (*(void (__stdcall **)(LPVOID, _DWORD *, int *))(*(_DWORD *)lpDD + 44))(lpDD, v17, v18);
    if ( v16 != 0 && (v17[2] & 0x80000) != 0 )
    {
      DevMode.dmSize = 156;
      EnumDisplaySettingsA(nullptr, 0xFFFFFFFF, &DevMode);
      v9[2] = (GUID *)DevMode.dmBitsPerPel;
      v9[3] = (GUID *)DevMode.dmDisplayFrequency;
      v9[0] = nullptr;
      v9[1] = nullptr;
      sub_404700(v9);
    }
    (*(void (__stdcall **)(LPVOID, int, _DWORD, _BYTE *, int (__stdcall *)(int, int)))(*(_DWORD *)lpDD + 32))(
      lpDD,
      1,
      0,
      v13,
      sub_4040C0);
    if ( (**(int (__stdcall ***)(LPVOID, void *, int *))lpDD)(lpDD, &unk_40D7D0, &v10) >= 0 )
    {
      (*(void (__stdcall **)(int, int (__stdcall *)(int, int, int, int), _BYTE *))(*(_DWORD *)v10 + 12))(
        v10,
        sub_403A40,
        v13);
      if ( (unsigned int)((v24 - v23) / 60) > 1 )
      {
        v5 = sub_404020(&v23, "RGB Emulation");
        if ( v5 != -1 && *(_BYTE *)(v23 + 60 * v5 + 56) == 0 )
          *(_BYTE *)(v23 + 60 * v5 + 56) = 1;
      }
      v6 = (*(int (__stdcall **)(LPVOID, int *))(*(_DWORD *)lpDD + 60))(lpDD, &v19);
      v7 = v19;
      if ( v6 < 0 )
        v7 = 0;
      v19 = v7;
      sub_402FC0(v20, v21);
      sub_402F60(v23, v24);
      sub_404670(v13);
      (*(void (__stdcall **)(int))(*(_DWORD *)v10 + 8))(v10);
    }
    (*(void (__stdcall **)(LPVOID))(*(_DWORD *)lpDD + 8))(lpDD);
  }
  v26 = -1;
  sub_403860();
  return true;
}

