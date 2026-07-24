// sub_420670 @ 0x420670   reasons: ['ea:0x420670']
int __thiscall sub_420670(char *this)
{
  int v2; // eax
  char *v3; // eax
  int v4; // eax
  int v5; // eax
  int v6; // eax
  int v8; // [esp-4h] [ebp-168h]
  int v9; // [esp+0h] [ebp-164h]
  int v10; // [esp+0h] [ebp-164h]
  int v11; // [esp+0h] [ebp-164h]
  _BYTE v12[104]; // [esp+Ch] [ebp-158h] BYREF
  _DWORD v13[21]; // [esp+74h] [ebp-F0h] BYREF
  _BYTE v14[4]; // [esp+C8h] [ebp-9Ch] BYREF
  int v15; // [esp+CCh] [ebp-98h]
  _BYTE v16[4]; // [esp+DCh] [ebp-88h] BYREF
  int v17; // [esp+E0h] [ebp-84h]
  _BYTE v18[4]; // [esp+F0h] [ebp-74h] BYREF
  int v19; // [esp+F4h] [ebp-70h]
  int v20[3]; // [esp+104h] [ebp-60h] BYREF
  _BYTE v21[12]; // [esp+120h] [ebp-44h] BYREF
  _BYTE v22[12]; // [esp+12Ch] [ebp-38h] BYREF
  _BYTE v23[12]; // [esp+138h] [ebp-2Ch] BYREF
  int v24; // [esp+144h] [ebp-20h]
  int v25[3]; // [esp+148h] [ebp-1Ch] BYREF
  char v26; // [esp+156h] [ebp-Eh] BYREF
  char v27; // [esp+157h] [ebp-Dh] BYREF
  int v28; // [esp+160h] [ebp-4h]

  if ( sub_48F550("system.video.lightmaps") != 0 )
  {
    v2 = sub_404920((int)v20, "maps/", (int)(this + 4));
    v28 = 0;
    sub_404100((int)v25, v2, ".mllev");
    LOBYTE(v28) = 2;
    _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::~basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(v20);
    _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(
      v23,
      v25);
    LOBYTE(v28) = 3;
    v3 = (char *)_STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::c_str(v25);
    v24 = sub_4AAE60(v3, v9);
    LOBYTE(v28) = 4;
    _STL::basic_streambuf<char,_STL::char_traits<char>>::basic_streambuf<char,_STL::char_traits<char>>(v13, v10);
    v13[0] = &PoL::VFileBuf::`vftable';
    LOBYTE(v28) = 5;
    _STL::basic_streambuf<char,_STL::char_traits<char>>::setg(v13);
    LOBYTE(v28) = 6;
    _STL::basic_istream<char,_STL::char_traits<char>>::basic_istream<char,_STL::char_traits<char>>(v12);
    LOBYTE(v28) = 7;
    sub_4108D0(v12);
    LOBYTE(v28) = 8;
    _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::operator=(this + 16, &off_68327C);
    v4 = _STL::allocator<char>::allocator<char>(&v27);
    LOBYTE(v28) = 9;
    _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(
      v22,
      "lightmap",
      v4);
    LOBYTE(v28) = 10;
    v5 = _STL::allocator<char>::allocator<char>(&v26);
    LOBYTE(v28) = 11;
    _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(
      v21,
      "general",
      v5);
    LOBYTE(v28) = 12;
    sub_411860(v14, v21);
    LOBYTE(v28) = 13;
    sub_411720(v18, v22);
    LOBYTE(v28) = 15;
    if ( v15 != 0 )
      sub_411DA0();
    LOBYTE(v28) = 16;
    _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::~basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(v21);
    LOBYTE(v28) = 17;
    _STL::allocator<char>::~allocator<char>(&v26);
    LOBYTE(v28) = 18;
    _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::~basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(v22);
    LOBYTE(v28) = 19;
    _STL::allocator<char>::~allocator<char>(&v27);
    v8 = *(_DWORD *)(*(_DWORD *)sub_411640(v16) + 248);
    LOBYTE(v28) = 20;
    sub_41E040(v8);
    LOBYTE(v28) = 19;
    if ( v17 != 0 )
      sub_411DA0();
    LOBYTE(v28) = 8;
    if ( v19 != 0 )
      sub_411DA0();
    LOBYTE(v28) = 7;
    sub_410A10(v11);
    LOBYTE(v28) = 6;
    _STL::basic_istream<char,_STL::char_traits<char>>::`vbase destructor'(v12);
    LOBYTE(v28) = 4;
    _STL::basic_streambuf<char,_STL::char_traits<char>>::~basic_streambuf<char,_STL::char_traits<char>>(v13);
    LOBYTE(v28) = 21;
    v6 = _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::c_str(v23);
    sub_4AB860(v6);
    LOBYTE(v28) = 2;
    _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::~basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(v23);
    v28 = -1;
    _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::~basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(v25);
  }
  sub_416DE0(this + 100, this + 88, this + 128);
  sub_418000(v9);
  return sub_433830(this + 232);
}
