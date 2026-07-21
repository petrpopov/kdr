// sub_408380 @ 0x408380   reasons: ['ea:0x408380', 'imp:FindFirstFileA', 'imp:FindNextFileA']
int __thiscall sub_408380(int this)
{
  int v2; // eax
  _DWORD *v3; // ebx
  int v4; // esi
  LPCSTR *v5; // eax
  HANDLE FirstFileA; // edi
  int v7; // eax
  int v8; // eax
  int v9; // eax
  int v10; // eax
  char v11; // bl
  _BYTE *v12; // ecx
  int v13; // eax
  int v14; // ecx
  WPARAM v15; // edi
  int v16; // esi
  int v18; // [esp-Ch] [ebp-248h]
  char *v19; // [esp-4h] [ebp-240h]
  int v20[3]; // [esp+10h] [ebp-22Ch] BYREF
  int v21[3]; // [esp+1Ch] [ebp-220h] BYREF
  int v22[3]; // [esp+28h] [ebp-214h] BYREF
  int v23[3]; // [esp+34h] [ebp-208h] BYREF
  _BYTE v24[12]; // [esp+40h] [ebp-1FCh] BYREF
  _BYTE v25[24]; // [esp+4Ch] [ebp-1F0h] BYREF
  _BYTE v26[12]; // [esp+64h] [ebp-1D8h] BYREF
  _BYTE v27[12]; // [esp+70h] [ebp-1CCh] BYREF
  _BYTE v28[12]; // [esp+7Ch] [ebp-1C0h] BYREF
  _BYTE v29[12]; // [esp+88h] [ebp-1B4h] BYREF
  _BYTE v30[12]; // [esp+94h] [ebp-1A8h] BYREF
  _DWORD v31[3]; // [esp+A0h] [ebp-19Ch] BYREF
  _BYTE v32[12]; // [esp+ACh] [ebp-190h] BYREF
  _BYTE v33[12]; // [esp+B8h] [ebp-184h] BYREF
  _BYTE v34[12]; // [esp+C4h] [ebp-178h] BYREF
  _BYTE v35[12]; // [esp+D0h] [ebp-16Ch] BYREF
  _DWORD *v36; // [esp+DCh] [ebp-160h]
  int v37; // [esp+E0h] [ebp-15Ch] BYREF
  int v38; // [esp+E4h] [ebp-158h]
  struct _WIN32_FIND_DATAA FindFileData; // [esp+ECh] [ebp-150h] BYREF
  int v40; // [esp+238h] [ebp-4h]

  v38 = this;
  SendMessageA(*(HWND *)(this + 24), 0x14Bu, 0, 0);
  v2 = *(_DWORD *)(this + 16);
  v3 = (_DWORD *)(this + 12);
  v18 = *v3;
  v36 = v3;
  v4 = sub_407E10(v2, v2, v18);
  sub_407E90(v4, v3[1]);
  v3[1] = v4;
  _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(v26);
  v40 = 0;
  _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(v27);
  LOBYTE(v40) = 1;
  _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(v28);
  LOBYTE(v40) = 2;
  _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(v29);
  LOBYTE(v40) = 3;
  _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::operator=(v26, &unk_40D733);
  _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::operator=(v27, &unk_40D758);
  _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::operator=(v28, &unk_40D733);
  _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::operator=(v29, &unk_40D733);
  v40 = 4;
  sub_408B90(v26);
  v40 = 7;
  _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::~basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(v29);
  LOBYTE(v40) = 6;
  _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::~basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(v28);
  LOBYTE(v40) = 5;
  _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::~basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(v27);
  v40 = -1;
  _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::~basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(v26);
  v5 = (LPCSTR *)sub_405DA0((int)v23, (int)&unk_411190, &unk_40D760);
  FirstFileA = FindFirstFileA(*v5, &FindFileData);
  _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::~basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(v23);
  if ( FirstFileA != (HANDLE)-1 )
  {
    do
    {
      if ( (FindFileData.dwFileAttributes & 0x10) != 0 )
      {
        v7 = strcmp(FindFileData.cFileName, ".");
        if ( v7 != 0 )
          v7 = v7 < 0 ? -1 : 1;
        if ( v7 != 0 )
        {
          v8 = strcmp(FindFileData.cFileName, "..");
          if ( v8 != 0 )
            v8 = v8 < 0 ? -1 : 1;
          if ( v8 != 0 )
          {
            sub_404A50(v25);
            v40 = 8;
            v37 = 0;
            _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(v35);
            LOBYTE(v40) = 9;
            _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(v34);
            LOBYTE(v40) = 10;
            _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(v30);
            LOBYTE(v40) = 11;
            _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(v31);
            LOBYTE(v40) = 12;
            _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(v32);
            LOBYTE(v40) = 13;
            _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(v33);
            LOBYTE(v40) = 14;
            v9 = sub_405DA0((int)v22, (int)&unk_411190, "\\");
            LOBYTE(v40) = 15;
            v10 = sub_405DA0((int)v21, v9, FindFileData.cFileName);
            LOBYTE(v40) = 16;
            v19 = *(char **)sub_405DA0((int)v20, v10, "\\info.txt");
            LOBYTE(v40) = 17;
            v11 = sub_404C30(v19);
            LOBYTE(v40) = 16;
            _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::~basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(v20);
            LOBYTE(v40) = 15;
            _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::~basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(v21);
            LOBYTE(v40) = 14;
            _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::~basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(v22);
            if ( v11 == 0 )
              goto LABEL_22;
            _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::clear(v30);
            _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::clear(v31);
            _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::clear(v32);
            _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::clear(v33);
            while ( (unsigned __int8)sub_406240(v25, &v37, v35) != 0 )
            {
              if ( (unsigned __int8)sub_4062E0(v25, &v37, v34) != 0 )
              {
                if ( _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::compare(v35, "name") == 0 )
                {
                  v12 = v31;
LABEL_18:
                  _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::operator=(v12, v34);
                  continue;
                }
                if ( _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::compare(v35, "author") == 0 )
                {
                  v12 = v32;
                  goto LABEL_18;
                }
                if ( _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::compare(v35, "desc") == 0 )
                {
                  v12 = v33;
                  goto LABEL_18;
                }
              }
            }
            if ( v31[0] == v31[1] )
            {
LABEL_22:
              v3 = v36;
            }
            else
            {
              _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::operator=(
                v30,
                FindFileData.cFileName);
              v3 = v36;
              sub_408B90(v30);
            }
            LOBYTE(v40) = 20;
            _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::~basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(v33);
            LOBYTE(v40) = 19;
            _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::~basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(v32);
            LOBYTE(v40) = 18;
            _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::~basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(v31);
            LOBYTE(v40) = 10;
            _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::~basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(v30);
            LOBYTE(v40) = 9;
            _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::~basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(v34);
            LOBYTE(v40) = 8;
            _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::~basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(v35);
            v40 = -1;
            sub_404A80(v25);
          }
        }
      }
    }
    while ( FindNextFileA(FirstFileA, &FindFileData) );
    FindClose(FirstFileA);
  }
  v13 = sub_406920("game.mod");
  _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(
    v24,
    v13);
  v14 = v3[1] - *v3;
  v15 = 0;
  v40 = 21;
  if ( v14 / 48 != 0 )
  {
    v16 = 0;
    do
    {
      SendMessageA(*(HWND *)(v38 + 24), 0x143u, 0, *(_DWORD *)(v16 + *v3 + 12));
      if ( v15 == 0
        || _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::compare(v16 + *v3, v24) == 0 )
      {
        SendMessageA(*(HWND *)(v38 + 24), 0x14Eu, v15, 0);
        SetDlgItemTextA(*(HWND *)(v38 + 4), 1025, *(LPCSTR *)(v16 + *v3 + 24));
        SetDlgItemTextA(*(HWND *)(v38 + 4), 1026, *(LPCSTR *)(v16 + *v3 + 36));
      }
      ++v15;
      v16 += 48;
    }
    while ( v15 < (v3[1] - *v3) / 48 );
  }
  v40 = -1;
  return _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::~basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(v24);
}

