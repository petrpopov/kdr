// sub_40EF70 @ 0x40ef70   reasons: ['ea:0x40EF70']
_DWORD *__cdecl sub_40EF70(_DWORD *a1, int a2)
{
  _STL::basic_istream<char,_STL::char_traits<char>>::read(*a1, a2, 12);
  _STL::basic_istream<char,_STL::char_traits<char>>::read(*a1, a2 + 12, 12);
  _STL::basic_istream<char,_STL::char_traits<char>>::read(*a1, a2 + 24, 4);
  _STL::basic_istream<char,_STL::char_traits<char>>::read(*a1, a2 + 28, 8);
  _STL::basic_istream<char,_STL::char_traits<char>>::read(*a1, a2 + 36, 8);
  return a1;
}

