// sub_403A40 @ 0x403a40   reasons: ['ea:0x403A40']
int __stdcall sub_403A40(int a1, int a2, int *a3, int a4)
{
  int v4; // ebx
  int v5; // ecx
  char *v6; // esi
  __int64 v7; // xmm0_8
  int v8; // eax
  int v9; // edx
  int v10; // edi
  int v11; // ecx
  bool v12; // al
  _QWORD *v13; // eax
  char *v14; // ebx
  int v15; // eax
  int i; // ecx
  int v17; // eax
  int v18; // edi
  int v20; // [esp+14h] [ebp-58h]
  char v21; // [esp+1Bh] [ebp-51h] BYREF
  int v22; // [esp+1Ch] [ebp-50h]
  _BYTE v23[12]; // [esp+20h] [ebp-4Ch] BYREF
  _BYTE v24[12]; // [esp+2Ch] [ebp-40h] BYREF
  __int64 v25; // [esp+38h] [ebp-34h]
  __int64 v26; // [esp+40h] [ebp-2Ch]
  bool v27; // [esp+48h] [ebp-24h]
  char v28; // [esp+49h] [ebp-23h]
  char *v29; // [esp+4Ch] [ebp-20h] BYREF
  char *v30; // [esp+50h] [ebp-1Ch]
  char *v31; // [esp+54h] [ebp-18h]
  char v32; // [esp+58h] [ebp-14h]
  int v33; // [esp+68h] [ebp-4h]

  v22 = a4;
  _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(v23);
  v33 = 0;
  _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(v24);
  v29 = nullptr;
  v30 = nullptr;
  v31 = nullptr;
  v33 = 1;
  v32 = 0;
  _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::operator=(v23, a1);
  _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::operator=(v24, a2);
  v4 = a4;
  v5 = *a3;
  v6 = v30;
  v25 = *(_QWORD *)(a3 + 49);
  v7 = *(_QWORD *)(a3 + 51);
  v27 = (v5 & 0x80000) != 0;
  v8 = *(_DWORD *)(v22 + 812) - *(_DWORD *)(v22 + 808);
  v9 = 0;
  v26 = v7;
  v28 = BYTE2(v5) & 1;
  v20 = 0;
  if ( v8 >= 0 && (v8 & 0xFFFFFFF0) != 0 )
  {
    v10 = 0;
    do
    {
      v11 = *(_DWORD *)(v4 + 808);
      v12 = false;
      if ( *(_DWORD *)(v10 + v11 + 8) == 32 )
      {
        v12 = (a3[29] & 0x100) != 0;
        v4 = v22;
      }
      if ( *(_DWORD *)(v10 + v11 + 8) == 24 )
      {
        if ( (a3[29] & 0x200) != 0 )
          v12 = true;
        v9 = v20;
      }
      if ( *(int *)(v10 + v11) <= 2048 && v12 )
      {
        v13 = (_QWORD *)(v10 + v11);
        if ( v6 == v31 )
        {
          sub_4044B0(v6, v10 + v11, &v21, 1, 1);
          v6 = v30;
          v9 = v20;
        }
        else
        {
          if ( v6 != nullptr )
          {
            *(_QWORD *)v6 = *v13;
            *((_QWORD *)v6 + 1) = v13[1];
            v6 = v30;
          }
          v6 += 16;
          v30 = v6;
        }
      }
      ++v9;
      v10 += 16;
      v20 = v9;
    }
    while ( v9 < (*(_DWORD *)(v4 + 812) - *(_DWORD *)(v4 + 808)) >> 4 );
  }
  v14 = v29;
  if ( v29 != v6 )
  {
    v15 = (v6 - v29) >> 4;
    for ( i = 0; v15 != 1; ++i )
      v15 >>= 1;
    sub_4019A0(v29, v6, 0, 2 * i, v22);
    if ( (int)((v6 - v14) & 0xFFFFFFF0) <= 256 )
    {
      sub_4016F0(v14, v6, v22);
    }
    else
    {
      sub_4016F0(v14, v14 + 256, v22);
      sub_402730(v14 + 256, v6);
    }
    v14 = v29;
  }
  v17 = v22 + 820;
  v22 = v17;
  v18 = *(_DWORD *)(v17 + 4);
  if ( v18 == *(_DWORD *)(v17 + 8) )
  {
    sub_404310(v18, v23, &v21, 1, 1);
    v14 = v29;
  }
  else
  {
    LOBYTE(v33) = 2;
    if ( v18 != 0 )
    {
      _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(
        v18,
        v23);
      LOBYTE(v33) = 3;
      _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(
        v18 + 12,
        v24);
      *(_QWORD *)(v18 + 24) = v25;
      *(_QWORD *)(v18 + 32) = v26;
      *(_BYTE *)(v18 + 40) = v27;
      *(_BYTE *)(v18 + 41) = v28;
      LOBYTE(v33) = 4;
      sub_403490(&v29);
      *(_BYTE *)(v18 + 56) = v32;
      v14 = v29;
      v17 = v22;
    }
    *(_DWORD *)(v17 + 4) += 60;
  }
  v33 = 6;
  if ( v14 != nullptr )
    _STL::__node_alloc<1,0>::deallocate(v14, (v31 - v14) & 0xFFFFFFF0);
  LOBYTE(v33) = 5;
  _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::~basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(v24);
  v33 = -1;
  _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::~basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(v23);
  return 1;
}

