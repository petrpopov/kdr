// sub_41FED0 @ 0x41fed0   reasons: ['ea:0x41FED0']
LONG __thiscall sub_41FED0(char *this, int *a2)
{
  int v2; // eax
  void (__thiscall *v3)(_BYTE *, const char *, int); // esi
  int v4; // eax
  void (__stdcall *v5)(DWORD); // edi
  int v6; // eax
  LONG result; // eax
  volatile LONG *v8; // esi
  bool v9; // zf
  _DWORD *v10; // eax
  int v11; // edi
  int v12; // eax
  int v13; // eax
  volatile LONG *v14; // esi
  _DWORD *v15; // eax
  int v16; // edi
  _DWORD *v17; // eax
  _DWORD *v18; // eax
  _DWORD *v19; // eax
  int *v20; // esi
  unsigned int v21; // edx
  unsigned int v22; // edi
  int v23; // ecx
  int *v24; // edi
  volatile LONG *v25; // esi
  volatile LONG *v26; // esi
  int *v27; // eax
  int v28; // edi
  int v29; // edi
  int v30; // esi
  volatile LONG *v31; // esi
  int *v32; // eax
  int v33; // edi
  volatile LONG *v34; // esi
  int *v35; // eax
  int v36; // edi
  int v37; // [esp+0h] [ebp-160h]
  int v38; // [esp+4h] [ebp-15Ch]
  _BYTE v39[64]; // [esp+10h] [ebp-150h] BYREF
  char v40[4]; // [esp+50h] [ebp-110h] BYREF
  int v41; // [esp+54h] [ebp-10Ch]
  char v42[4]; // [esp+64h] [ebp-FCh] BYREF
  int v43; // [esp+68h] [ebp-F8h]
  char v44[4]; // [esp+78h] [ebp-E8h] BYREF
  LONG v45; // [esp+7Ch] [ebp-E4h]
  char v46[4]; // [esp+8Ch] [ebp-D4h] BYREF
  int v47; // [esp+90h] [ebp-D0h]
  int v48; // [esp+A0h] [ebp-C0h]
  int *v49; // [esp+A4h] [ebp-BCh]
  int *v50; // [esp+A8h] [ebp-B8h]
  _BYTE v51[12]; // [esp+ACh] [ebp-B4h] BYREF
  int v52; // [esp+B8h] [ebp-A8h] BYREF
  int v53; // [esp+BCh] [ebp-A4h]
  _BYTE v54[12]; // [esp+CCh] [ebp-94h] BYREF
  char v55[4]; // [esp+D8h] [ebp-88h] BYREF
  int v56; // [esp+DCh] [ebp-84h]
  char v57[16]; // [esp+ECh] [ebp-74h] BYREF
  char *v58; // [esp+FCh] [ebp-64h]
  int v59; // [esp+100h] [ebp-60h] BYREF
  int v60; // [esp+104h] [ebp-5Ch]
  int v61; // [esp+108h] [ebp-58h]
  _BYTE v62[12]; // [esp+10Ch] [ebp-54h] BYREF
  int v63; // [esp+118h] [ebp-48h]
  int v64; // [esp+11Ch] [ebp-44h]
  int v65; // [esp+120h] [ebp-40h]
  int v66; // [esp+124h] [ebp-3Ch]
  int v67; // [esp+128h] [ebp-38h]
  int v68; // [esp+12Ch] [ebp-34h]
  int v69; // [esp+130h] [ebp-30h]
  int v70; // [esp+134h] [ebp-2Ch]
  int v71; // [esp+138h] [ebp-28h]
  int v72; // [esp+13Ch] [ebp-24h]
  _DWORD *v73; // [esp+140h] [ebp-20h]
  int v74; // [esp+144h] [ebp-1Ch]
  _DWORD *v75; // [esp+148h] [ebp-18h] BYREF
  char v76; // [esp+14Dh] [ebp-13h] BYREF
  char v77; // [esp+14Eh] [ebp-12h] BYREF
  char v78; // [esp+14Fh] [ebp-11h] BYREF
  _DWORD *v79; // [esp+150h] [ebp-10h]
  int v80; // [esp+15Ch] [ebp-4h]

  v58 = this;
  v2 = _STL::allocator<char>::allocator<char>(&v78);
  v3 = (void (__thiscall *)(_BYTE *, const char *, int))_STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>;
  v80 = 0;
  _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(
    v51,
    "floors",
    v2);
  LOBYTE(v80) = 1;
  v4 = _STL::allocator<char>::allocator<char>(&v76);
  LOBYTE(v80) = 2;
  _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(
    v57,
    "general",
    v4);
  LOBYTE(v80) = 3;
  sub_411860(v40, v57);
  LOBYTE(v80) = 4;
  sub_411720(v42, v51);
  LOBYTE(v80) = 6;
  if ( v41 != 0 )
    sub_411DA0();
  LOBYTE(v80) = 7;
  _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::~basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(v57);
  LOBYTE(v80) = 8;
  _STL::allocator<char>::~allocator<char>(&v76);
  LOBYTE(v80) = 9;
  _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::~basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(v51);
  LOBYTE(v80) = 10;
  _STL::allocator<char>::~allocator<char>(&v78);
  sub_4113E0(v55);
  LOBYTE(v80) = 11;
  while ( 1 )
  {
    v5 = Sleep;
    v6 = sub_4116F0(v44);
    LOBYTE(v80) = 12;
    HIBYTE(a2) = sub_410CD0(v6);
    result = v45;
    LOBYTE(v80) = 11;
    v79 = (_DWORD *)v45;
    if ( v45 != 0 )
    {
      v8 = (volatile LONG *)(v45 + 12);
      while ( InterlockedExchange(v8, 1) != 0 )
        Sleep(1u);
      v9 = v79[1]-- == 1;
      if ( v9 )
      {
        InterlockedExchange(v8, 0);
        (*(void (__thiscall **)(_DWORD *))(*v79 + 4))(v79);
        while ( InterlockedExchange(v8, 1) != 0 )
          Sleep(1u);
        v10 = v79;
        --v79[2];
        v11 = v10[2];
        result = InterlockedExchange(v8, 0);
        if ( v11 == 0 )
          result = (*(int (__thiscall **)(_DWORD *))(*v79 + 8))(v79);
        v5 = Sleep;
      }
      else
      {
        result = InterlockedExchange(v8, 0);
      }
      v3 = (void (__thiscall *)(_BYTE *, const char *, int))_STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>;
    }
    if ( HIBYTE(a2) == 0 )
      break;
    v12 = _STL::allocator<char>::allocator<char>(&v77);
    LOBYTE(v80) = 13;
    v3(v54, "sound", v12);
    LOBYTE(v80) = 14;
    sub_411720(v46, v54);
    LOBYTE(v80) = 16;
    _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::~basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(v54);
    LOBYTE(v80) = 17;
    _STL::allocator<char>::~allocator<char>(&v77);
    sub_411640(&v52);
    LOBYTE(v80) = 18;
    while ( 1 )
    {
      v13 = sub_4116F0(v44);
      LOBYTE(v80) = 19;
      HIBYTE(a2) = sub_410CF0(v13);
      LOBYTE(v80) = 18;
      v79 = (_DWORD *)v45;
      if ( v45 != 0 )
      {
        v14 = (volatile LONG *)(v45 + 12);
        while ( InterlockedExchange(v14, 1) != 0 )
          v5(1u);
        v9 = v79[1]-- == 1;
        if ( v9 )
        {
          InterlockedExchange(v14, 0);
          (*(void (__thiscall **)(_DWORD *))(*v79 + 4))(v79);
          while ( InterlockedExchange(v14, 1) != 0 )
            v5(1u);
          v15 = v79;
          --v79[2];
          v16 = v15[2];
          InterlockedExchange(v14, 0);
          if ( v16 == 0 )
            (*(void (__thiscall **)(_DWORD *))(*v79 + 8))(v79);
        }
        else
        {
          InterlockedExchange(v14, 0);
        }
      }
      if ( HIBYTE(a2) == 0 )
        break;
      v75 = nullptr;
      v17 = (_DWORD *)_STL::__node_alloc<1,0>::allocate(32);
      *v17 = v17;
      v17[1] = v17;
      v75 = v17;
      LOBYTE(v80) = 20;
      v18 = (_DWORD *)mll::utils::operator>>(v52 + 248, &v75);
      _STL::basic_istream<char,_STL::char_traits<char>>::read(*v18, v39, 64);
      v59 = 0;
      v60 = 0;
      v61 = 0;
      LOBYTE(v80) = 21;
      _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(v62);
      v63 = 0;
      v66 = 0;
      LOBYTE(v80) = 22;
      v19 = operator new(4u);
      if ( v19 != nullptr )
        *v19 = 0;
      else
        v19 = nullptr;
      v57[12] = 0;
      v73 = v19;
      sub_41A010(v19, 0);
      LOBYTE(v80) = 23;
      sub_4387F0(&v75, v39);
      v79 = v58 + 2272;
      v20 = *((int **)v58 + 569);
      if ( v20 == *((int **)v58 + 570) )
      {
        sub_421A50(v20, &v59, (char *)&a2 + 3, 1, 1);
        v24 = (int *)v74;
        a2 = (int *)v74;
      }
      else
      {
        v48 = *((_DWORD *)v58 + 569);
        v49 = v20;
        LOBYTE(v80) = 24;
        if ( v20 != nullptr )
        {
          v21 = (int)((unsigned __int64)(715827883LL * (v60 - v59)) >> 32) >> 1;
          *v20 = 0;
          v20[1] = 0;
          v50 = v20;
          v20[2] = 0;
          v22 = v21 + (v21 >> 31);
          if ( v22 != 0 )
            v23 = _STL::__node_alloc<1,0>::allocate(12 * v22);
          else
            v23 = 0;
          *v20 = v23;
          v20[1] = v23;
          v20[2] = v23 + 12 * v22;
          LOBYTE(v80) = 25;
          v20[1] = sub_405340(v59, v60, v23);
          LOBYTE(v80) = 26;
          _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(
            v20 + 3,
            v62);
          v20[6] = v63;
          v20[7] = v64;
          v20[8] = v65;
          v20[9] = v66;
          v20[10] = v67;
          v20[11] = v68;
          v20[12] = v69;
          v20[13] = v70;
          v20[14] = v71;
          v20[15] = v72;
          v20[16] = (int)v73;
          v20[17] = v74;
          v24 = (int *)v74;
          a2 = (int *)v74;
          if ( v74 != 0 )
          {
            v25 = (volatile LONG *)(v74 + 12);
            if ( InterlockedExchange((volatile LONG *)(v74 + 12), 1) != 0 )
            {
              do
                Sleep(1u);
              while ( InterlockedExchange(v25, 1) != 0 );
              v24 = a2;
            }
            ++v24[1];
            InterlockedExchange(v25, 0);
            v24 = (int *)v74;
            a2 = (int *)v74;
          }
          v79[1] += 72;
        }
        else
        {
          v24 = (int *)v74;
          *((_DWORD *)v58 + 569) += 72;
          a2 = v24;
        }
      }
      LOBYTE(v80) = 27;
      if ( v24 != nullptr )
      {
        v26 = v24 + 3;
        while ( InterlockedExchange(v26, 1) != 0 )
          Sleep(1u);
        v9 = a2[1]-- == 1;
        if ( v9 )
        {
          InterlockedExchange(v26, 0);
          (*(void (__thiscall **)(int *))(*a2 + 4))(a2);
          while ( InterlockedExchange(v26, 1) != 0 )
            Sleep(1u);
          v27 = a2;
          --a2[2];
          v28 = v27[2];
          InterlockedExchange(v26, 0);
          if ( v28 == 0 )
            (*(void (__thiscall **)(int *))(*a2 + 8))(a2);
        }
        else
        {
          InterlockedExchange(v26, 0);
        }
      }
      LOBYTE(v80) = 28;
      _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::~basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(v62);
      a2 = &v59;
      v29 = v60;
      v30 = v59;
      LOBYTE(v80) = 29;
      if ( v59 != v60 )
      {
        do
        {
          _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::~basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(v30);
          v30 += 12;
        }
        while ( v30 != v29 );
        v30 = v59;
      }
      LOBYTE(v80) = 20;
      if ( v30 != 0 )
        _STL::__node_alloc<1,0>::deallocate(v30, 12 * ((v61 - v30) / 12));
      LOBYTE(v80) = 18;
      sub_421CA0(v37, v38);
      if ( v75 != nullptr )
        _STL::__node_alloc<1,0>::deallocate(v75, 32);
      sub_410D90(&v52);
      v5 = Sleep;
    }
    LOBYTE(v80) = 17;
    a2 = (int *)v53;
    if ( v53 != 0 )
    {
      v31 = (volatile LONG *)(v53 + 12);
      while ( InterlockedExchange(v31, 1) != 0 )
        Sleep(1u);
      v9 = a2[1]-- == 1;
      if ( v9 )
      {
        InterlockedExchange(v31, 0);
        (*(void (__thiscall **)(int *))(*a2 + 4))(a2);
        while ( InterlockedExchange(v31, 1) != 0 )
          Sleep(1u);
        v32 = a2;
        --a2[2];
        v33 = v32[2];
        InterlockedExchange(v31, 0);
        if ( v33 == 0 )
          (*(void (__thiscall **)(int *))(*a2 + 8))(a2);
      }
      else
      {
        InterlockedExchange(v31, 0);
      }
    }
    LOBYTE(v80) = 11;
    a2 = (int *)v47;
    if ( v47 != 0 )
    {
      v34 = (volatile LONG *)(v47 + 12);
      while ( InterlockedExchange(v34, 1) != 0 )
        Sleep(1u);
      v9 = a2[1]-- == 1;
      if ( v9 )
      {
        InterlockedExchange(v34, 0);
        (*(void (__thiscall **)(int *))(*a2 + 4))(a2);
        while ( InterlockedExchange(v34, 1) != 0 )
          Sleep(1u);
        v35 = a2;
        --a2[2];
        v36 = v35[2];
        InterlockedExchange(v34, 0);
        if ( v36 == 0 )
          (*(void (__thiscall **)(int *))(*a2 + 8))(a2);
        goto LABEL_78;
      }
      InterlockedExchange(v34, 0);
      sub_410D10(v55);
      v3 = (void (__thiscall *)(_BYTE *, const char *, int))_STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>;
    }
    else
    {
LABEL_78:
      sub_410D10(v55);
      v3 = (void (__thiscall *)(_BYTE *, const char *, int))_STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>;
    }
  }
  LOBYTE(v80) = 10;
  if ( v56 != 0 )
    result = sub_411DA0();
  v80 = -1;
  if ( v43 != 0 )
    return sub_411DA0();
  return result;
}
