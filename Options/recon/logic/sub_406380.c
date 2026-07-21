// sub_406380 @ 0x406380   reasons: ['ea:0x406380']
void __cdecl sub_406380(char a1)
{
  int v1; // eax
  int v2; // eax
  const char **v3; // eax
  FILE *v4; // esi
  _BYTE v5[12]; // [esp+Ch] [ebp-30h] BYREF
  int v6[3]; // [esp+18h] [ebp-24h] BYREF
  int v7[3]; // [esp+24h] [ebp-18h] BYREF
  int v8; // [esp+38h] [ebp-4h]

  if ( a1 == 0 || byte_411158 != 0 )
  {
    v1 = sub_406560(v5);
    v8 = 0;
    v2 = sub_405DA0((int)v6, v1, "\\");
    LOBYTE(v8) = 1;
    v3 = (const char **)sub_405DA0((int)v7, v2, Src);
    v4 = fopen(*v3, "wt");
    _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::~basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(v7);
    LOBYTE(v8) = 0;
    _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::~basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(v6);
    v8 = -1;
    _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::~basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(v5);
    if ( v4 != nullptr )
    {
      sub_4064C0(v4);
      sub_406460(v4);
      sub_406510(v4);
      fclose(v4);
    }
  }
}

