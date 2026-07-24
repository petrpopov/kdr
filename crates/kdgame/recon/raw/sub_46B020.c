// sub_46B020 @ 0x46b020   reasons: ["str:'-nointro'", "str:'mist_logo.bik'"]
int sub_46B020()
{
  int v0; // eax
  int v1; // eax
  int v2; // eax
  int v3; // eax
  int v4; // eax
  int v5; // eax
  void **v7; // [esp+Ch] [ebp-30h] BYREF
  char v8; // [esp+10h] [ebp-2Ch]
  int (__cdecl *v9)(int, int); // [esp+14h] [ebp-28h]
  int v10; // [esp+18h] [ebp-24h] BYREF
  int v11; // [esp+1Ch] [ebp-20h]
  int v12; // [esp+20h] [ebp-1Ch]
  int v13; // [esp+24h] [ebp-18h]
  int v14; // [esp+28h] [ebp-14h]
  char v15; // [esp+2Eh] [ebp-Eh] BYREF
  char v16; // [esp+2Fh] [ebp-Dh] BYREF
  int v17; // [esp+38h] [ebp-4h]

  if ( (unsigned __int8)sub_43D2D0("-nointro") == 0 )
  {
    v10 = 0;
    v11 = 0;
    v12 = 0;
    v17 = 0;
    v0 = _STL::allocator<char>::allocator<char>(&v16);
    LOBYTE(v17) = 1;
    _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(
      &v7,
      "pub_logo.bik",
      v0);
    v1 = v11;
    LOBYTE(v17) = 2;
    if ( v11 == v12 )
    {
      sub_40AE70(v11, &v7, &v15, 1, 1);
    }
    else
    {
      v14 = v11;
      v13 = v11;
      LOBYTE(v17) = 3;
      if ( v11 != 0 )
      {
        _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(
          v11,
          &v7);
        v1 = v11;
      }
      v11 = v1 + 12;
    }
    LOBYTE(v17) = 1;
    _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::~basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(&v7);
    LOBYTE(v17) = 0;
    _STL::allocator<char>::~allocator<char>(&v16);
    v2 = _STL::allocator<char>::allocator<char>(&v16);
    LOBYTE(v17) = 4;
    _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(
      &v7,
      "mist_logo.bik",
      v2);
    v3 = v11;
    LOBYTE(v17) = 5;
    if ( v11 == v12 )
    {
      sub_40AE70(v11, &v7, &v15, 1, 1);
    }
    else
    {
      v13 = v11;
      v14 = v11;
      LOBYTE(v17) = 6;
      if ( v11 != 0 )
      {
        _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(
          v11,
          &v7);
        v3 = v11;
      }
      v11 = v3 + 12;
    }
    LOBYTE(v17) = 4;
    _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::~basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(&v7);
    LOBYTE(v17) = 0;
    _STL::allocator<char>::~allocator<char>(&v16);
    v4 = _STL::allocator<char>::allocator<char>(&v16);
    LOBYTE(v17) = 7;
    _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(
      &v7,
      "intro.bik",
      v4);
    v5 = v11;
    LOBYTE(v17) = 8;
    if ( v11 == v12 )
    {
      sub_40AE70(v11, &v7, &v15, 1, 1);
    }
    else
    {
      v13 = v11;
      v14 = v11;
      LOBYTE(v17) = 9;
      if ( v11 != 0 )
      {
        _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(
          v11,
          &v7);
        v5 = v11;
      }
      v11 = v5 + 12;
    }
    LOBYTE(v17) = 7;
    _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::~basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(&v7);
    LOBYTE(v17) = 0;
    _STL::allocator<char>::~allocator<char>(&v16);
    v7 = &SafetyBinkPlayer::`vftable';
    v8 = 0;
    v9 = sub_46BBB0;
    LOBYTE(v17) = 10;
    sub_46BCE0(&v10);
    v7 = &DDFrame::Controller::`vftable';
    v17 = -1;
    sub_408290(&v10);
  }
  if ( (unsigned __int8)sub_43D2D0("-level") != 0 || (unsigned __int8)sub_43D2D0("-load") != 0 )
    return sub_4797D0(1);
  else
    return sub_4797D0(0);
}

