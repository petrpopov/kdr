// sub_40C280 @ 0x40c280   reasons: ['ea:0x40C280']
int __thiscall sub_40C280(int *this, unsigned int a2)
{
  int v3; // edi
  int v4; // ebx
  unsigned int v5; // ecx
  _BYTE v7[12]; // [esp+10h] [ebp-18h] BYREF
  int v8; // [esp+24h] [ebp-4h]

  _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(v7);
  v3 = *(this + 1);
  v4 = *this;
  v5 = (v3 - *this) / 12;
  v8 = 0;
  if ( a2 >= v5 )
    sub_40A6C0(v3, a2 - v5, v7);
  else
    sub_40B4F0(v4 + 12 * a2, v3);
  v8 = -1;
  return _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::~basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(v7);
}

