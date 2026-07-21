// sub_409540 @ 0x409540
unsigned int __thiscall sub_409540(HWND *this, unsigned int a2, int a3, int a4, int a5)
{
  unsigned int result; // eax
  int v6; // ebx
  int v7; // ebx
  WPARAM v8; // eax
  int v9; // eax
  int v10; // [esp+20h] [ebp-1Ch]
  WPARAM v11; // [esp+24h] [ebp-18h]
  WPARAM wParam; // [esp+2Ch] [ebp-10h]

  result = (dword_411144 - dword_411140) / 832;
  if ( result > a2 || (a2 & 0x80000000) != 0 )
  {
    v6 = dword_411140 + 832 * a2;
    result = (*(_DWORD *)(v6 + 824) - *(_DWORD *)(v6 + 820)) / 60;
    if ( result > a3 || a3 < 0 )
    {
      sub_403950(*(_DWORD *)(v6 + 820) + 4 * (15 * a3 + 11));
      GetWindowTextA(*(this + 6), String, 100);
      v10 = atoi(String);
      v11 = 0;
      wParam = 0;
      SendMessageA(*(this + 6), 0x14Bu, 0, 0);
      v7 = dword_4111AC;
      do
      {
        if ( (v7 & 1) == 0 )
        {
          v7 |= 1u;
          dword_4111AC = v7;
          dword_4111A8 = 0;
          dword_4111A4 = 0;
          dword_4111A0 = 0;
          dword_41119C = 0;
        }
        if ( dword_41119C != 0 )
        {
          if ( (v7 & 1) == 0 )
          {
            dword_4111AC = v7 | 1;
            dword_4111A8 = 0;
            dword_4111A4 = 0;
            dword_4111A0 = 0;
            dword_41119C = 0;
          }
          wsprintfA(String, "%d", dword_4111A4);
          SendMessageA(*(this + 6), 0x143u, 0, (LPARAM)String);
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
          v8 = wParam;
          if ( v10 == dword_4111A4 )
            v8 = v11;
          wParam = v8;
          ++v11;
        }
      }
      while ( (unsigned __int8)sub_408CF0(a4, a5, -1, -2) != 0 );
      SendMessageA(*(this + 6), 0x14Eu, wParam, 0);
      GetWindowTextA(*(this + 6), String, 100);
      v9 = atoi(String);
      return sub_4099A0(a2, a3, a4, a5, v9);
    }
  }
  return result;
}

