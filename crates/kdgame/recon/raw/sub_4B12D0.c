// sub_4B12D0 @ 0x4b12d0   reasons: ['ea:0x4B12D0']
float *__thiscall sub_4B12D0(float *this)
{
  float *v1; // ebx
  int v2; // eax
  char *v3; // eax
  int v4; // esi
  unsigned int v5; // edi
  int v6; // esi
  int v7; // ebx
  int v8; // eax
  int v9; // eax
  int v10; // ebx
  int v11; // eax
  int v12; // eax
  int v13; // ebx
  int v14; // eax
  int v15; // eax
  int v16; // eax
  int v18; // [esp-Ch] [ebp-14Ch] BYREF
  int v19; // [esp-8h] [ebp-148h]
  const char *v20; // [esp-4h] [ebp-144h]
  int v21; // [esp+0h] [ebp-140h]
  int v22; // [esp+4h] [ebp-13Ch]
  _BYTE v23[104]; // [esp+10h] [ebp-130h] BYREF
  _DWORD v24[21]; // [esp+78h] [ebp-C8h] BYREF
  _BYTE v25[12]; // [esp+CCh] [ebp-74h] BYREF
  int v26; // [esp+D8h] [ebp-68h]
  unsigned int v27; // [esp+F4h] [ebp-4Ch]
  _BYTE v28[12]; // [esp+108h] [ebp-38h] BYREF
  int v29; // [esp+114h] [ebp-2Ch]
  _BYTE v30[12]; // [esp+118h] [ebp-28h] BYREF
  _BYTE *v31; // [esp+124h] [ebp-1Ch] BYREF
  float *v32; // [esp+128h] [ebp-18h]
  char v33; // [esp+12Fh] [ebp-11h] BYREF
  float v34; // [esp+130h] [ebp-10h]
  int v35; // [esp+13Ch] [ebp-4h]

  v1 = this;
  v32 = this;
  *this = 0.1;
  *(this + 1) = 1.0;
  *(this + 2) = 420.0;
  v2 = _STL::allocator<char>::allocator<char>(&v33);
  v35 = 0;
  _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(
    v30,
    "scripts/camera.txt",
    v2);
  LOBYTE(v35) = 1;
  _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(
    v28,
    v30);
  LOBYTE(v35) = 2;
  v3 = (char *)_STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::c_str(v30);
  v29 = sub_4AAE60(v3, v21);
  LOBYTE(v35) = 4;
  _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::~basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(v30);
  LOBYTE(v35) = 5;
  _STL::allocator<char>::~allocator<char>(&v33);
  v4 = v29;
  if ( v29 != 0 && *(_DWORD *)(v29 + 28) != 0 )
  {
    _STL::basic_streambuf<char,_STL::char_traits<char>>::basic_streambuf<char,_STL::char_traits<char>>(v24, v21);
    v24[0] = &PoL::VFileBuf::`vftable';
    v18 = *(_DWORD *)(v4 + 16);
    LOBYTE(v35) = 6;
    _STL::basic_streambuf<char,_STL::char_traits<char>>::setg(v24);
    LOBYTE(v35) = 7;
    _STL::basic_istream<char,_STL::char_traits<char>>::basic_istream<char,_STL::char_traits<char>>(v23);
    sub_407940(v25);
    v31 = v23;
    LOBYTE(v35) = 9;
    sub_406E40(&v31, v25);
    v5 = 0;
    if ( v27 != 0 )
    {
      v6 = 0;
      do
      {
        v20 = "near-clip-plane-person";
        v7 = *(_DWORD *)(v6 + **(_DWORD **)v26) + 12 * *(_DWORD *)(v26 + 4);
        v34 = COERCE_FLOAT(_STL::char_traits<char>::length("near-clip-plane-person"));
        v8 = _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::size(v7);
        if ( v8 != LODWORD(v34)
          || (v20 = (const char *)LODWORD(v34),
              v9 = _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::data(
                     v7,
                     "near-clip-plane-person"),
              _STL::char_traits<char>::compare(v9) != 0) )
        {
          v20 = "near-clip-plane-free";
          v10 = *(_DWORD *)(v6 + **(_DWORD **)v26) + 12 * *(_DWORD *)(v26 + 4);
          v34 = COERCE_FLOAT(_STL::char_traits<char>::length("near-clip-plane-free"));
          v11 = _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::size(v10);
          if ( v11 != LODWORD(v34)
            || (v20 = (const char *)LODWORD(v34),
                v12 = _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::data(
                        v10,
                        "near-clip-plane-free"),
                _STL::char_traits<char>::compare(v12) != 0) )
          {
            v20 = "far-clip-plane";
            v13 = *(_DWORD *)(**(_DWORD **)v26 + v6) + 12 * *(_DWORD *)(v26 + 4);
            v34 = COERCE_FLOAT(_STL::char_traits<char>::length("far-clip-plane"));
            v14 = _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::size(v13);
            if ( v14 != LODWORD(v34)
              || (v20 = (const char *)LODWORD(v34),
                  v15 = _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::data(
                          v13,
                          "far-clip-plane"),
                  _STL::char_traits<char>::compare(v15) != 0) )
            {
              v1 = v32;
            }
            else
            {
              _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(
                &v18,
                *(_DWORD *)(**(_DWORD **)(v26 + 8) + v6) + 12 * *(_DWORD *)(v26 + 12));
              v34 = sub_41B580(v18, v19);
              v1 = v32;
              v32[2] = v34;
            }
          }
          else
          {
            _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(
              &v18,
              *(_DWORD *)(v6 + **(_DWORD **)(v26 + 8)) + 12 * *(_DWORD *)(v26 + 12));
            v34 = sub_41B580(v18, v19);
            v1 = v32;
            v32[1] = v34;
          }
        }
        else
        {
          _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(
            &v18,
            *(_DWORD *)(v6 + **(_DWORD **)(v26 + 8)) + 12 * *(_DWORD *)(v26 + 12));
          v34 = sub_41B580(v18, v19);
          v1 = v32;
          *v32 = v34;
        }
        ++v5;
        v6 += 12;
      }
      while ( v5 < v27 );
    }
    LOBYTE(v35) = 8;
    sub_4080A0(v21, v22);
    LOBYTE(v35) = 7;
    _STL::basic_istream<char,_STL::char_traits<char>>::`vbase destructor'(v23);
    LOBYTE(v35) = 5;
    _STL::basic_streambuf<char,_STL::char_traits<char>>::~basic_streambuf<char,_STL::char_traits<char>>(v24);
  }
  v35 = 10;
  v16 = _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::c_str(v28);
  sub_4AB860(v16);
  v35 = -1;
  _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::~basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(v28);
  return v1;
}
