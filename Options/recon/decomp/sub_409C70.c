// sub_409C70 @ 0x409c70
unsigned int __thiscall sub_409C70(HWND *this, unsigned int a2, signed int a3)
{
  unsigned int result; // eax
  int v4; // edi
  HWND *v5; // ebx
  int v6; // eax
  int v7; // eax
  WPARAM v8; // esi
  WPARAM v9; // ecx
  HWND *v10; // ebx
  HWND v11; // [esp-10h] [ebp-50h]
  int v12; // [esp+20h] [ebp-20h] BYREF
  int v13; // [esp+24h] [ebp-1Ch] BYREF
  HWND *v14; // [esp+28h] [ebp-18h]
  WPARAM wParam; // [esp+2Ch] [ebp-14h]
  WPARAM v16; // [esp+30h] [ebp-10h]
  int v17; // [esp+3Ch] [ebp-4h]

  v14 = this;
  result = (dword_411144 - dword_411140) / 832;
  v17 = 0;
  if ( result > a2 || (a2 & 0x80000000) != 0 )
  {
    v4 = dword_411140 + 832 * a2;
    result = (*(_DWORD *)(v4 + 824) - *(_DWORD *)(v4 + 820)) / 60;
    if ( result > a3 || a3 < 0 )
    {
      sub_403950(*(_DWORD *)(v4 + 820) + 4 * (15 * a3 + 11));
      v5 = v14;
      GetWindowTextA(v14[5], Buffer, 100);
      sscanf(Buffer, "%dx%d", &v12, &v13);
      v11 = v5[5];
      v16 = 0;
      wParam = 0;
      SendMessageA(v11, 0x14Bu, 0, 0);
      v6 = dword_4111AC;
      if ( (dword_4111AC & 1) == 0 )
      {
        v6 = dword_4111AC | 1;
        dword_4111AC |= 1u;
        dword_4111A8 = 0;
        dword_4111A4 = 0;
        dword_4111A0 = 0;
        dword_41119C = 0;
      }
      if ( dword_41119C != 0 )
      {
        if ( (v6 & 1) == 0 )
        {
          v6 |= 1u;
          dword_4111AC = v6;
          dword_4111A8 = 0;
          dword_4111A4 = 0;
          dword_4111A0 = 0;
          dword_41119C = 0;
        }
        if ( (v6 & 1) == 0 )
        {
          dword_4111AC = v6 | 1;
          dword_4111A8 = 0;
          dword_4111A4 = 0;
          dword_4111A0 = 0;
          dword_41119C = 0;
        }
        wsprintfA(Buffer, "%dx%d", dword_41119C, dword_4111A0);
        SendMessageA(v14[5], 0x143u, 0, (LPARAM)Buffer);
        v7 = dword_4111AC;
        if ( (dword_4111AC & 1) == 0 )
        {
          v7 = dword_4111AC | 1;
          dword_4111AC |= 1u;
          dword_4111A8 = 0;
          dword_4111A4 = 0;
          dword_4111A0 = 0;
          dword_41119C = 0;
        }
        if ( v12 == dword_41119C )
        {
          if ( (v7 & 1) == 0 )
          {
            dword_4111AC = v7 | 1;
            dword_4111A8 = 0;
            dword_4111A4 = 0;
            dword_4111A0 = 0;
            dword_41119C = 0;
          }
          v8 = wParam;
          v9 = v16;
          if ( v13 == dword_4111A0 )
            v8 = v16;
          wParam = v8;
        }
        else
        {
          v9 = v16;
        }
        v16 = v9 + 1;
      }
      v10 = v14;
      SendMessageA(v14[5], 0x14Eu, wParam, 0);
      GetWindowTextA(v10[5], Buffer, 100);
      sscanf(Buffer, "%dx%d", &v12, &v13);
      return sub_409540(v10, a2, a3, v12, v13);
    }
  }
  return result;
}

