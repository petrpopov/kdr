// sub_41E040 @ 0x41e040   reasons: ['ea:0x41E040']
int __thiscall sub_41E040(char *this, int a2)
{
  int v3; // edi
  void *v4; // eax
  void *v5; // esi
  int v6; // eax
  _BYTE v8[12]; // [esp+10h] [ebp-3Ch] BYREF
  int v9; // [esp+1Ch] [ebp-30h]
  void *v10; // [esp+30h] [ebp-1Ch]
  int v11; // [esp+34h] [ebp-18h] BYREF
  int v12; // [esp+38h] [ebp-14h] BYREF
  int v13; // [esp+3Ch] [ebp-10h] BYREF
  int v14; // [esp+48h] [ebp-4h]

  v3 = a2;
  _STL::basic_istream<char,_STL::char_traits<char>>::read(a2, &v12, 4);
  _STL::basic_istream<char,_STL::char_traits<char>>::read(v3, &v13, 4);
  _STL::basic_istream<char,_STL::char_traits<char>>::read(v3, &a2, 4);
  _STL::basic_istream<char,_STL::char_traits<char>>::read(v3, &v11, 4);
  sub_4B4DC0(v8);
  v14 = 0;
  sub_4B4EC0(v12, v13, a2);
  _STL::basic_istream<char,_STL::char_traits<char>>::read(v3, v9, v11);
  if ( dword_70E840 == nullptr )
  {
    v4 = operator new(0x24u);
    v10 = v4;
    LOBYTE(v14) = 1;
    if ( v4 != nullptr )
      v5 = (void *)sub_4B5390(v4);
    else
      v5 = nullptr;
    LOBYTE(v14) = 0;
    dword_70E840 = v5;
  }
  v6 = _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::c_str(this + 16);
  sub_4B5430(v6, v8, 0, 0);
  sub_4B5010(v8);
  v14 = -1;
  return sub_4B4E00(v8);
}

