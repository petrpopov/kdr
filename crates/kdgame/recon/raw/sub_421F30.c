// sub_421F30 @ 0x421f30   reasons: ['ea:0x421F30']
int __thiscall sub_421F30(int this, int a2, int a3)
{
  unsigned int v3; // esi
  int v4; // ebx
  int v5; // edi
  int v6; // eax
  int v7; // eax
  int v8; // eax
  int v9; // eax
  int v11; // [esp+14h] [ebp-14h]
  int v12; // [esp+18h] [ebp-10h]

  v12 = this;
  v3 = 0;
  if ( *(_DWORD *)(this + 40) != 0 )
  {
    v4 = 0;
    while ( 1 )
    {
      v11 = *(_DWORD *)(v4 + **(_DWORD **)(this + 60)) + 12 * *(_DWORD *)(this + 64);
      v5 = _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::size(v11);
      if ( v5 == _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::size(a3) )
      {
        v6 = _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::size(v11);
        v7 = _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::data(a3, v6);
        v8 = _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::data(v11, v7);
        if ( _STL::char_traits<char>::compare(v8) == 0 )
          break;
      }
      this = v12;
      ++v3;
      v4 += 12;
      if ( v3 >= *(_DWORD *)(v12 + 40) )
        goto LABEL_6;
    }
    sub_404100(a2, *(_DWORD *)(**(_DWORD **)(v12 + 68) + 12 * v3) + 12 * *(_DWORD *)(v12 + 72), ".shader");
    return a2;
  }
  else
  {
LABEL_6:
    v9 = _STL::allocator<char>::allocator<char>((char *)&a3 + 3);
    _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(
      a2,
      &unk_6820FC,
      v9);
    _STL::allocator<char>::~allocator<char>((char *)&a3 + 3);
    return a2;
  }
}
