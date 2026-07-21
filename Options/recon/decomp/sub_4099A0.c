// sub_4099A0 @ 0x4099a0
unsigned int __thiscall sub_4099A0(HWND *this, unsigned int a2, signed int wParam, int a4, int a5, int a6)
{
  unsigned int result; // eax
  int v7; // ebx
  int v8; // ebx
  WPARAM v9; // edi
  int v10; // [esp+20h] [ebp-14h]
  int v12; // [esp+3Ch] [ebp+8h]
  WPARAM wParama; // [esp+40h] [ebp+Ch]

  result = (dword_411144 - dword_411140) / 832;
  if ( result > a2 || (a2 & 0x80000000) != 0 )
  {
    v7 = 832 * a2 + dword_411140;
    result = (*(_DWORD *)(v7 + 824) - *(_DWORD *)(v7 + 820)) / 60;
    if ( result > wParam || wParam < 0 )
    {
      sub_403950(*(_DWORD *)(v7 + 820) + 44 + 60 * wParam);
      sub_40A020(a4, a5, a6, -2);
      GetWindowTextA(*(this + 7), byte_411280, 100);
      v10 = atoi(byte_411280);
      wParama = 0;
      v12 = 0;
      SendMessageA(*(this + 7), 0x14Bu, 0, 0);
      v8 = dword_4111AC;
      do
      {
        if ( (v8 & 1) == 0 )
        {
          v8 |= 1u;
          dword_4111AC = v8;
          dword_4111A8 = 0;
          dword_4111A4 = 0;
          dword_4111A0 = 0;
          dword_41119C = 0;
        }
        if ( dword_41119C != 0 )
        {
          if ( (v8 & 1) == 0 )
          {
            dword_4111AC = v8 | 1;
            dword_4111A8 = 0;
            dword_4111A4 = 0;
            dword_4111A0 = 0;
            dword_41119C = 0;
          }
          wsprintfA(byte_411280, "%d", dword_4111A8);
          SendMessageA(*(this + 7), 0x143u, 0, (LPARAM)byte_411280);
          v8 = dword_4111AC;
          if ( (dword_4111AC & 1) == 0 )
          {
            v8 = dword_4111AC | 1;
            dword_4111AC |= 1u;
            dword_4111A8 = 0;
            dword_4111A4 = 0;
            dword_4111A0 = 0;
            dword_41119C = 0;
          }
          v9 = v12;
          if ( v10 == dword_4111A8 )
            v9 = wParama;
          v12 = v9;
          ++wParama;
        }
        else
        {
          v9 = v12;
        }
      }
      while ( (unsigned __int8)sub_408CF0(a4, a5, a6, -1) != 0 );
      return SendMessageA(*(this + 7), 0x14Eu, v9, 0);
    }
  }
  return result;
}

