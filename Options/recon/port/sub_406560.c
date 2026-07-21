// sub_406560 @ 0x406560   reasons: ['imp:SHGetPathFromIDListA', 'imp:SHGetSpecialFolderLocation']
int __cdecl sub_406560(int a1)
{
  int v1; // eax
  _BYTE v3[12]; // [esp+8h] [ebp-12Ch] BYREF
  int v4; // [esp+14h] [ebp-120h]
  int v5; // [esp+18h] [ebp-11Ch]
  LPITEMIDLIST ppidl; // [esp+1Ch] [ebp-118h] BYREF
  CHAR pszPath[260]; // [esp+20h] [ebp-114h] BYREF
  int v8; // [esp+130h] [ebp-4h]

  v4 = a1;
  _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(a1);
  v8 = 0;
  v5 = 1;
  if ( SHGetSpecialFolderLocation(nullptr, 26, &ppidl) >= 0 )
  {
    SHGetPathFromIDListA(ppidl, pszPath);
    _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::operator=(a1, pszPath);
    _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::operator+=(a1, "\\");
    v1 = sub_406660(v3);
    v8 = 1;
    _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::operator+=(a1, v1);
    LOBYTE(v8) = 0;
    _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::~basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(v3);
    CoTaskMemFree(ppidl);
  }
  return a1;
}

