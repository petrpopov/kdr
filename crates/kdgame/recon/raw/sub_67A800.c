// sub_67A800 @ 0x67a800   reasons: ["str:'\\\\system.cfg'"]
int sub_67A800()
{
  int v0; // eax
  _BYTE v2[12]; // [esp+4h] [ebp-18h] BYREF
  int v3; // [esp+18h] [ebp-4h]

  v0 = sub_48F270(v2);
  v3 = 0;
  sub_404100((int)&unk_70D900, v0, "\\system.cfg");
  v3 = -1;
  _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::~basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(v2);
  return sub_63FB77(sub_67E620);
}

