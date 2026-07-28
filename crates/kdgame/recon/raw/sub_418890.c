// sub_418890 @ 0x418890   reasons: ['ea:0x418890']
_DWORD *__cdecl sub_418890(_DWORD *a1, int a2)
{
  _DWORD *v2; // ebx
  int v3; // ecx
  int v4; // eax
  unsigned int v5; // ecx
  void *v6; // ecx
  int *v7; // esi
  unsigned int v8; // ecx
  int v9; // edi
  int v10; // esi
  char *v11; // eax
  char *v12; // edi
  int v13; // eax
  char *v14; // ecx
  void *v15; // eax
  int v16; // ecx
  _DWORD *v17; // edi
  unsigned int v19; // ecx
  int *v20; // ebx
  int v21; // edi
  unsigned int v22; // edi
  unsigned int v23; // edi
  char v24[44]; // [esp+10h] [ebp-84h] BYREF
  _BYTE v25[12]; // [esp+3Ch] [ebp-58h] BYREF
  _BYTE v26[12]; // [esp+48h] [ebp-4Ch] BYREF
  _DWORD v27[2]; // [esp+54h] [ebp-40h] BYREF
  int v28; // [esp+5Ch] [ebp-38h] BYREF
  unsigned int i; // [esp+60h] [ebp-34h]
  int v30; // [esp+64h] [ebp-30h] BYREF
  void *v31; // [esp+68h] [ebp-2Ch]
  unsigned int v32; // [esp+6Ch] [ebp-28h] BYREF
  int v33; // [esp+70h] [ebp-24h] BYREF
  int v34; // [esp+74h] [ebp-20h] BYREF
  int v35; // [esp+78h] [ebp-1Ch] BYREF
  void *v36; // [esp+7Ch] [ebp-18h]
  int v37; // [esp+80h] [ebp-14h] BYREF
  int v38; // [esp+90h] [ebp-4h]

  v2 = a1;
  v3 = *a1;
  v35 = 0;
  _STL::basic_istream<char,_STL::char_traits<char>>::read(v3, &v34, 4);
  v4 = v34;
  if ( v34 == -1 )
  {
    _STL::basic_istream<char,_STL::char_traits<char>>::read(*a1, &v35, 4);
    _STL::basic_istream<char,_STL::char_traits<char>>::read(*a1, &v37, 4);
    v4 = v37;
  }
  else
  {
    v37 = v34;
  }
  sub_40C280(v4);
  v5 = *(_DWORD *)(a2 + 104);
  v28 = *(_DWORD *)(a2 + 100);
  i = v5;
  sub_418330(a1, &v28);
  _STL::basic_istream<char,_STL::char_traits<char>>::read(*a1, &v33, 4);
  i = a2 + 60;
  sub_419C30(v33, 0, 0, 0);
  v6 = *(void **)(a2 + 64);
  v30 = *(_DWORD *)(a2 + 60);
  v31 = v6;
  sub_4182C0(a1, &v30);
  _STL::basic_istream<char,_STL::char_traits<char>>::read(*a1, &v32, 4);
  v7 = (int *)(a2 + 72);
  v8 = (*(_DWORD *)(a2 + 76) - *(_DWORD *)(a2 + 72)) / 44;
  v31 = (void *)(a2 + 72);
  if ( v32 >= v8 )
    sub_418E00(*(_DWORD *)(a2 + 76), v32 - v8, v24);
  else
    *(_DWORD *)(a2 + 76) = sub_418460(*(_DWORD *)(a2 + 76), *(_DWORD *)(a2 + 76), *v7 + 44 * v32);
  v9 = *v7;
  if ( *v7 != *(_DWORD *)(a2 + 76) )
  {
    v10 = *(_DWORD *)(a2 + 76);
    do
    {
      sub_40EF70(a1, v9);
      v9 += 44;
    }
    while ( v9 != v10 );
    v7 = (int *)v31;
  }
  v27[0] = &load_helper::`vftable';
  v27[1] = a1;
  v11 = (char *)operator new(0x50u);
  v12 = v11;
  v31 = v11;
  v38 = 0;
  if ( v11 != nullptr )
  {
    *(_DWORD *)v11 = 0;
    *((_DWORD *)v11 + 1) = 0;
    *((_DWORD *)v11 + 2) = 0;
    v11[12] = 0;
    LOBYTE(v38) = 1;
    v11[16] = 1;
    sub_63FCE6(v11 + 44, 4, 8, sub_418710, sub_418810);
    *((_DWORD *)v12 + 19) = 1;
  }
  else
  {
    v12 = nullptr;
  }
  v13 = a2;
  v38 = -1;
  v14 = *(char **)(a2 + 96);
  v36 = v14;
  if ( v12 != v14 )
  {
    v31 = v14;
    if ( v14 != nullptr )
    {
      v38 = 2;
      sub_63FBFA(v14 + 44, 4, 8, sub_418810);
      v15 = v36;
      v38 = -1;
      if ( *(_DWORD *)v36 != 0 )
      {
        _STL::__node_alloc<1,0>::deallocate(*(_DWORD *)v36, (*((_DWORD *)v36 + 2) - *(_DWORD *)v36) & 0xFFFFFFFC);
        v15 = v36;
      }
      operator delete(v15);
      v13 = a2;
    }
  }
  *(_DWORD *)(v13 + 96) = v12;
  if ( (*(unsigned __int8 (__thiscall **)(_DWORD *, int, char *))v27[0])(v27, v13, v12) != 0 )
  {
    v16 = 8;
    v17 = v12 + 44;
    v36 = (void *)8;
    do
    {
      if ( *v17 != 0 )
      {
        sub_419CF0(v27, *v17);
        v16 = (int)v36;
      }
      ++v17;
      v36 = (void *)--v16;
    }
    while ( v16 != 0 );
    v2 = a1;
  }
  if ( v35 <= 1 )
  {
    v19 = i;
    *(_BYTE *)(a2 + 28) = 1;
    v20 = *(int **)v19;
    for ( i = *(_DWORD *)(v19 + 4); (unsigned int)v20 < i; v20 += 6 )
    {
      v21 = *v20;
      if ( *v20 >= (unsigned int)((v7[1] - *v7) / 44) )
        _STL::__stl_throw_out_of_range("vector");
      sub_40CBF0(*v7 + 44 * v21);
      v22 = v20[1];
      if ( v22 >= (v7[1] - *v7) / 44 )
        _STL::__stl_throw_out_of_range("vector");
      sub_40CBF0(*v7 + 44 * v22);
      v23 = v20[2];
      if ( v23 >= (v7[1] - *v7) / 44 )
        _STL::__stl_throw_out_of_range("vector");
      sub_40CBF0(*v7 + 44 * v23);
    }
    return a1;
  }
  else
  {
    *(_BYTE *)(a2 + 28) = 1;
    _STL::basic_istream<char,_STL::char_traits<char>>::read(*v2, v25, 12);
    _STL::basic_istream<char,_STL::char_traits<char>>::read(*v2, v26, 12);
    sub_40CBF0(v25);
    sub_40CBF0(v26);
    return v2;
  }
}

