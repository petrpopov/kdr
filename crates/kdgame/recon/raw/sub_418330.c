// sub_418330 @ 0x418330   reasons: ['ea:0x418330']
_DWORD *__cdecl sub_418330(_DWORD *a1, int *a2)
{
  int v2; // edi
  _DWORD *v3; // esi
  int v4; // edx

  v2 = *a2;
  if ( *a2 == a2[1] )
    return a1;
  v3 = a1;
  do
  {
    _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::clear(v2);
    v4 = *v3;
    LOBYTE(a1) = 1;
    if ( _STL::ios_base::operator void *(v4 + *(_DWORD *)(*(_DWORD *)v4 + 4)) != 0 )
    {
      do
      {
        _STL::basic_istream<char,_STL::char_traits<char>>::read(*v3, &a1, 1);
        if ( (_BYTE)a1 == 0 )
          break;
        _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::operator+=(v2, a1);
      }
      while ( _STL::ios_base::operator void *(*v3 + *(_DWORD *)(*(_DWORD *)*v3 + 4)) != 0 );
    }
    v2 += 12;
  }
  while ( v2 != a2[1] );
  return v3;
}

