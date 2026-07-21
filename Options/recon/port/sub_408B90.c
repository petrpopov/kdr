// sub_408B90 @ 0x408b90   reasons: ['ea:0x408B90']
_DWORD *__thiscall sub_408B90(_DWORD *this, int a2)
{
  _DWORD *result; // eax
  int v3; // ebx
  char v5; // [esp+1Fh] [ebp-Dh] BYREF
  int v6; // [esp+28h] [ebp-4h]

  result = this;
  v3 = *(this + 1);
  if ( v3 == *(this + 2) )
    return (_DWORD *)sub_408990(v3, a2, &v5, 1, 1);
  v6 = 0;
  if ( v3 != 0 )
  {
    _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(
      v3,
      a2);
    _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(
      v3 + 12,
      a2 + 12);
    _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(
      v3 + 24,
      a2 + 24);
    LOBYTE(v6) = 3;
    _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(
      v3 + 36,
      a2 + 36);
    result = this;
  }
  result[1] += 48;
  return result;
}

