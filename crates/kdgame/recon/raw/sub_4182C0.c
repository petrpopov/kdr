// sub_4182C0 @ 0x4182c0   reasons: ['ea:0x4182C0']
_DWORD *__cdecl sub_4182C0(_DWORD *a1, int *a2)
{
  int v2; // esi

  v2 = *a2;
  if ( *a2 == a2[1] )
    return a1;
  do
  {
    _STL::basic_istream<char,_STL::char_traits<char>>::read(*a1, v2, 4);
    _STL::basic_istream<char,_STL::char_traits<char>>::read(*a1, v2 + 4, 4);
    _STL::basic_istream<char,_STL::char_traits<char>>::read(*a1, v2 + 8, 4);
    _STL::basic_istream<char,_STL::char_traits<char>>::read(*a1, v2 + 12, 4);
    _STL::basic_istream<char,_STL::char_traits<char>>::read(*a1, v2 + 16, 4);
    *(_DWORD *)(v2 + 20) = -1;
    v2 += 24;
  }
  while ( v2 != a2[1] );
  return a1;
}

