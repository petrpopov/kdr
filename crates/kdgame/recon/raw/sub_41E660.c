// sub_41E660 @ 0x41e660   reasons: ['ea:0x41E660']
LONG __thiscall sub_41E660(_DWORD *this, int a2)
{
  int v2; // eax
  int v3; // eax
  void (__stdcall *v4)(DWORD); // edi
  int v5; // eax
  LONG result; // eax
  volatile LONG *v7; // esi
  bool v8; // zf
  int v9; // eax
  int v10; // edi
  int v11; // eax
  void (__thiscall *v12)(_DWORD *, const char *, int); // esi
  int v13; // eax
  volatile LONG *v14; // esi
  int v15; // eax
  int v16; // edi
  _DWORD *v17; // eax
  _DWORD *v18; // eax
  int v19; // eax
  _DWORD *v20; // esi
  int v21; // eax
  int v22; // eax
  int v23; // eax
  _DWORD *v24; // eax
  _DWORD *v25; // esi
  int v26; // eax
  volatile LONG *v27; // esi
  int v28; // eax
  int v29; // edi
  volatile LONG *v30; // esi
  int v31; // eax
  int v32; // edi
  int v33; // [esp+2Ch] [ebp-2C8h]
  int v34; // [esp+2Ch] [ebp-2C8h]
  int v35; // [esp+2Ch] [ebp-2C8h]
  int v36; // [esp+40h] [ebp-2B4h]
  int v37; // [esp+44h] [ebp-2B0h]
  _BYTE v38[64]; // [esp+50h] [ebp-2A4h] BYREF
  char v39[4]; // [esp+90h] [ebp-264h] BYREF
  _BYTE v40[12]; // [esp+94h] [ebp-260h] BYREF
  _BYTE v41[72]; // [esp+A0h] [ebp-254h] BYREF
  char v42[12]; // [esp+E8h] [ebp-20Ch] BYREF
  char v43[4]; // [esp+F4h] [ebp-200h] BYREF
  int v44; // [esp+F8h] [ebp-1FCh]
  char v45[4]; // [esp+108h] [ebp-1ECh] BYREF
  int v46; // [esp+10Ch] [ebp-1E8h]
  char v47[4]; // [esp+11Ch] [ebp-1D8h] BYREF
  LONG v48; // [esp+120h] [ebp-1D4h]
  char v49[4]; // [esp+130h] [ebp-1C4h] BYREF
  int v50; // [esp+134h] [ebp-1C0h]
  _BYTE v51[12]; // [esp+144h] [ebp-1B0h] BYREF
  _BYTE v52[12]; // [esp+150h] [ebp-1A4h] BYREF
  char v53[4]; // [esp+15Ch] [ebp-198h] BYREF
  int v54; // [esp+160h] [ebp-194h]
  _BYTE v55[12]; // [esp+170h] [ebp-184h] BYREF
  _BYTE v56[12]; // [esp+17Ch] [ebp-178h] BYREF
  _BYTE v57[12]; // [esp+188h] [ebp-16Ch] BYREF
  int v58; // [esp+194h] [ebp-160h] BYREF
  int v59; // [esp+198h] [ebp-15Ch]
  _DWORD v60[3]; // [esp+1A8h] [ebp-14Ch] BYREF
  _DWORD v61[3]; // [esp+1B4h] [ebp-140h] BYREF
  _DWORD v62[2]; // [esp+1C0h] [ebp-134h] BYREF
  _DWORD v63[2]; // [esp+1C8h] [ebp-12Ch] BYREF
  _DWORD v64[3]; // [esp+1D0h] [ebp-124h] BYREF
  int v65; // [esp+1DCh] [ebp-118h] BYREF
  int v66; // [esp+1E0h] [ebp-114h]
  _DWORD *v67; // [esp+1E4h] [ebp-110h] BYREF
  _DWORD *v68; // [esp+1E8h] [ebp-10Ch]
  int v69; // [esp+1ECh] [ebp-108h]
  int v70; // [esp+1F0h] [ebp-104h] BYREF
  int v71; // [esp+1F4h] [ebp-100h]
  int v72; // [esp+1F8h] [ebp-FCh]
  char v73; // [esp+1FEh] [ebp-F6h] BYREF
  char v74; // [esp+1FFh] [ebp-F5h] BYREF
  char v75; // [esp+200h] [ebp-F4h] BYREF
  char v76; // [esp+201h] [ebp-F3h] BYREF
  char v77; // [esp+202h] [ebp-F2h] BYREF
  char v78; // [esp+203h] [ebp-F1h] BYREF
  _DWORD *v79; // [esp+204h] [ebp-F0h] BYREF
  int v80; // [esp+208h] [ebp-ECh]
  char v81; // [esp+20Fh] [ebp-E5h] BYREF
  _BYTE v82[212]; // [esp+210h] [ebp-E4h] BYREF
  int v83; // [esp+2F0h] [ebp-4h]

  v68 = this;
  sub_451230();
  v2 = _STL::allocator<char>::allocator<char>(&v77);
  v83 = 0;
  _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(
    v52,
    "floors",
    v2);
  LOBYTE(v83) = 1;
  v3 = _STL::allocator<char>::allocator<char>(&v73);
  LOBYTE(v83) = 2;
  _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(
    v56,
    "general",
    v3);
  LOBYTE(v83) = 3;
  sub_411860(v43, v56);
  LOBYTE(v83) = 4;
  sub_411720(v45, v52);
  LOBYTE(v83) = 6;
  if ( v44 != 0 )
    sub_411DA0();
  LOBYTE(v83) = 7;
  _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::~basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(v56);
  LOBYTE(v83) = 8;
  _STL::allocator<char>::~allocator<char>(&v73);
  LOBYTE(v83) = 9;
  _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::~basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(v52);
  LOBYTE(v83) = 10;
  _STL::allocator<char>::~allocator<char>(&v77);
  sub_4113E0(v53);
  LOBYTE(v83) = 11;
  while ( 1 )
  {
    v4 = Sleep;
    v5 = sub_4116F0(v47);
    LOBYTE(v83) = 12;
    v81 = sub_410CD0(v5);
    result = v48;
    LOBYTE(v83) = 11;
    v80 = v48;
    if ( v48 != 0 )
    {
      v7 = (volatile LONG *)(v48 + 12);
      while ( InterlockedExchange(v7, 1) != 0 )
        Sleep(1u);
      v8 = (*(_DWORD *)(v80 + 4))-- == 1;
      if ( v8 )
      {
        InterlockedExchange(v7, 0);
        (*(void (__thiscall **)(int))(*(_DWORD *)v80 + 4))(v80);
        while ( InterlockedExchange(v7, 1) != 0 )
          Sleep(1u);
        v9 = v80;
        --*(_DWORD *)(v80 + 8);
        v10 = *(_DWORD *)(v9 + 8);
        result = InterlockedExchange(v7, 0);
        if ( v10 == 0 )
          result = (*(int (__thiscall **)(int))(*(_DWORD *)v80 + 8))(v80);
        v4 = Sleep;
      }
      else
      {
        result = InterlockedExchange(v7, 0);
      }
    }
    if ( v81 == 0 )
      break;
    v11 = _STL::allocator<char>::allocator<char>(&v75);
    v12 = (void (__thiscall *)(_DWORD *, const char *, int))_STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>;
    LOBYTE(v83) = 13;
    _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(
      v51,
      "effect",
      v11);
    LOBYTE(v83) = 14;
    sub_411720(v49, v51);
    LOBYTE(v83) = 16;
    _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::~basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(v51);
    LOBYTE(v83) = 17;
    _STL::allocator<char>::~allocator<char>(&v75);
    sub_411640(&v58);
    LOBYTE(v83) = 18;
    while ( 1 )
    {
      v13 = sub_4116F0(v47);
      LOBYTE(v83) = 19;
      v81 = sub_410CF0(v13);
      LOBYTE(v83) = 18;
      v80 = v48;
      if ( v48 != 0 )
      {
        v14 = (volatile LONG *)(v48 + 12);
        while ( InterlockedExchange(v14, 1) != 0 )
          v4(1u);
        v8 = (*(_DWORD *)(v80 + 4))-- == 1;
        if ( v8 )
        {
          InterlockedExchange(v14, 0);
          (*(void (__thiscall **)(int))(*(_DWORD *)v80 + 4))(v80);
          while ( InterlockedExchange(v14, 1) != 0 )
            v4(1u);
          v15 = v80;
          --*(_DWORD *)(v80 + 8);
          v16 = *(_DWORD *)(v15 + 8);
          InterlockedExchange(v14, 0);
          if ( v16 == 0 )
            (*(void (__thiscall **)(int))(*(_DWORD *)v80 + 8))(v80);
        }
        else
        {
          InterlockedExchange(v14, 0);
        }
        v12 = (void (__thiscall *)(_DWORD *, const char *, int))_STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>;
      }
      if ( v81 == 0 )
        break;
      v79 = nullptr;
      v17 = (_DWORD *)_STL::__node_alloc<1,0>::allocate(32);
      *v17 = v17;
      v17[1] = v17;
      v79 = v17;
      LOBYTE(v83) = 20;
      v18 = (_DWORD *)mll::utils::operator>>(v58 + 248, &v79);
      _STL::basic_istream<char,_STL::char_traits<char>>::read(*v18, v38, 64);
      v19 = _STL::allocator<char>::allocator<char>(&v78);
      LOBYTE(v83) = 21;
      v12(v64, "light", v19);
      v20 = v79;
      LOBYTE(v66) = 0;
      v33 = *v79;
      LOBYTE(v83) = 22;
      sub_41B020(&v67, v33, v79, v64);
      if ( v67 == v20
        || (v21 = _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::_M_compare(
                    v64[0],
                    v64[1],
                    v67[2],
                    v67[3]),
            v81 = 1,
            v21 < 0) )
      {
        v81 = 0;
      }
      LOBYTE(v83) = 21;
      _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::~basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(v64);
      LOBYTE(v83) = 20;
      _STL::allocator<char>::~allocator<char>(&v78);
      if ( v81 != 0 )
      {
        v22 = _STL::allocator<char>::allocator<char>(&v76);
        v12 = (void (__thiscall *)(_DWORD *, const char *, int))_STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>;
        LOBYTE(v83) = 23;
        _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(
          v55,
          "light_power",
          v22);
        LOBYTE(v69) = 0;
        v34 = *v79;
        LOBYTE(v83) = 24;
        sub_41AB70(v62, v34, v79, v55, v69);
        if ( v62[0] == v62[1] )
        {
          v72 = 1132396544;
        }
        else
        {
          _STL::basic_istringstream<char,_STL::char_traits<char>,_STL::allocator<char>>::basic_istringstream<char,_STL::char_traits<char>,_STL::allocator<char>>(
            v82,
            v62[0] + 20,
            8,
            1);
          LOBYTE(v83) = 25;
          _STL::basic_istream<char,_STL::char_traits<char>>::operator>>(v82, &v65);
          v72 = v65;
          LOBYTE(v83) = 24;
          _STL::basic_istringstream<char,_STL::char_traits<char>,_STL::allocator<char>>::`vbase destructor'(v82);
        }
        LOBYTE(v83) = 23;
        _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::~basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(v55);
        LOBYTE(v83) = 20;
        _STL::allocator<char>::~allocator<char>(&v76);
        v23 = _STL::allocator<char>::allocator<char>(&v74);
        LOBYTE(v83) = 26;
        _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(
          v57,
          "light_dist",
          v23);
        LOBYTE(v71) = 0;
        v35 = *v79;
        LOBYTE(v83) = 27;
        sub_41AB70(v63, v35, v79, v57, v71);
        if ( v63[0] == v63[1] )
        {
          v80 = 1120403456;
        }
        else
        {
          _STL::basic_istringstream<char,_STL::char_traits<char>,_STL::allocator<char>>::basic_istringstream<char,_STL::char_traits<char>,_STL::allocator<char>>(
            v82,
            v63[0] + 20,
            8,
            1);
          LOBYTE(v83) = 28;
          _STL::basic_istream<char,_STL::char_traits<char>>::operator>>(v82, &v70);
          v80 = v70;
          LOBYTE(v83) = 27;
          _STL::basic_istringstream<char,_STL::char_traits<char>,_STL::allocator<char>>::`vbase destructor'(v82);
        }
        LOBYTE(v83) = 26;
        _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::~basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(v57);
        LOBYTE(v83) = 20;
        _STL::allocator<char>::~allocator<char>(&v74);
        v60[0] = 1056964608;
        v60[1] = 1056964608;
        v60[2] = 1056964608;
        v24 = (_DWORD *)sub_41A4B0(v42, v60, v38);
        v61[0] = *v24;
        v61[1] = v24[1];
        v61[2] = v24[2];
        sub_451090(v61, v72, v80);
      }
      else
      {
        _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(v40);
        LOBYTE(v83) = 29;
        _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(v41);
        LOBYTE(v83) = 30;
        sub_4385F0(&v79, v38);
        v25 = v68;
        v26 = v68[572];
        if ( v26 == v68[573] )
        {
          sub_4218C0(v26, v39, &v81, 1, 1);
        }
        else
        {
          v72 = v68[572];
          v80 = v26;
          LOBYTE(v83) = 31;
          if ( v26 != 0 )
            sub_41BCE0(v39);
          v25[572] += 88;
        }
        LOBYTE(v83) = 32;
        _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::~basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(v41);
        LOBYTE(v83) = 20;
        _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::~basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(v40);
        v12 = (void (__thiscall *)(_DWORD *, const char *, int))_STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>;
      }
      LOBYTE(v83) = 18;
      sub_421CA0(v36, v37);
      if ( v79 != nullptr )
        _STL::__node_alloc<1,0>::deallocate(v79, 32);
      sub_410D90(&v58);
      v4 = Sleep;
    }
    LOBYTE(v83) = 17;
    v80 = v59;
    if ( v59 != 0 )
    {
      v27 = (volatile LONG *)(v59 + 12);
      while ( InterlockedExchange(v27, 1) != 0 )
        Sleep(1u);
      v8 = (*(_DWORD *)(v80 + 4))-- == 1;
      if ( v8 )
      {
        InterlockedExchange(v27, 0);
        (*(void (__thiscall **)(int))(*(_DWORD *)v80 + 4))(v80);
        while ( InterlockedExchange(v27, 1) != 0 )
          Sleep(1u);
        v28 = v80;
        --*(_DWORD *)(v80 + 8);
        v29 = *(_DWORD *)(v28 + 8);
        InterlockedExchange(v27, 0);
        if ( v29 == 0 )
          (*(void (__thiscall **)(int))(*(_DWORD *)v80 + 8))(v80);
      }
      else
      {
        InterlockedExchange(v27, 0);
      }
    }
    LOBYTE(v83) = 11;
    v80 = v50;
    if ( v50 != 0 )
    {
      v30 = (volatile LONG *)(v50 + 12);
      while ( InterlockedExchange(v30, 1) != 0 )
        Sleep(1u);
      v8 = (*(_DWORD *)(v80 + 4))-- == 1;
      if ( v8 )
      {
        InterlockedExchange(v30, 0);
        (*(void (__thiscall **)(int))(*(_DWORD *)v80 + 4))(v80);
        while ( InterlockedExchange(v30, 1) != 0 )
          Sleep(1u);
        v31 = v80;
        --*(_DWORD *)(v80 + 8);
        v32 = *(_DWORD *)(v31 + 8);
        InterlockedExchange(v30, 0);
        if ( v32 == 0 )
          (*(void (__thiscall **)(int))(*(_DWORD *)v80 + 8))(v80);
        goto LABEL_65;
      }
      InterlockedExchange(v30, 0);
      sub_410D10(v53);
    }
    else
    {
LABEL_65:
      sub_410D10(v53);
    }
  }
  LOBYTE(v83) = 10;
  if ( v54 != 0 )
    result = sub_411DA0();
  v83 = -1;
  if ( v46 != 0 )
    return sub_411DA0();
  return result;
}
