// sub_409860 @ 0x409860   reasons: ['ea:0x409860']
int __thiscall sub_409860(HWND *this, int a2)
{
  HWND *v2; // esi
  HWND v3; // edi
  LRESULT v4; // eax
  WPARAM v5; // edi
  int v6; // ecx
  int v7; // edx
  int v8; // eax
  LRESULT v9; // esi
  LPARAM v10; // eax
  unsigned int v11; // edx
  LRESULT v14; // [esp+14h] [ebp-Ch]
  int v15; // [esp+18h] [ebp-8h]
  LPARAM lParam; // [esp+1Ch] [ebp-4h]

  v2 = this;
  v3 = *(this + 4);
  v4 = SendMessageA(v3, 0x147u, 0, 0);
  if ( v4 == -1 )
    v14 = -1;
  else
    v14 = SendMessageA(v3, 0x150u, v4, 0);
  v5 = 0;
  SendMessageA(v2[4], 0x14Bu, 0, 0);
  lParam = 0;
  if ( (*(_DWORD *)(832 * a2 + dword_411140 + 824) - *(_DWORD *)(832 * a2 + dword_411140 + 820)) / 60 > 0 )
  {
    v6 = 0;
    v15 = 0;
    do
    {
      v7 = 832 * a2;
      v8 = *(_DWORD *)(832 * a2 + dword_411140 + 820);
      if ( *(_BYTE *)(v8 + v6 + 56) != 0 )
      {
        v10 = lParam;
      }
      else
      {
        v9 = SendMessageA(v2[4], 0x143u, 0, *(_DWORD *)(v8 + v6 + 12));
        SendMessageA(*(this + 4), 0x151u, v9, lParam);
        v10 = lParam;
        v6 = v15;
        v7 = 832 * a2;
        if ( v14 == lParam )
          v5 = v9;
        v2 = this;
      }
      lParam = v10 + 1;
      v15 = v6 + 60;
      v6 += 60;
      v11 = (int)((unsigned __int64)(2290649225LL
                                   * (*(_DWORD *)(v7 + dword_411140 + 824) - *(_DWORD *)(v7 + dword_411140 + 820))) >> 32) >> 5;
    }
    while ( v10 + 1 < (int)(v11 + (v11 >> 31)) );
  }
  SendMessageA(v2[4], 0x14Eu, v5, 0);
  return sub_409C70(a2, v5);
}

