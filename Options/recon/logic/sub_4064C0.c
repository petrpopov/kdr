// sub_4064C0 @ 0x4064c0   reasons: ['str:\'%s "%d"\'']
int __cdecl sub_4064C0(FILE *Stream)
{
  int result; // eax
  int v2; // esi

  result = dword_411178;
  v2 = *(_DWORD *)(dword_411178 + 8);
  if ( v2 != dword_411178 )
  {
    do
    {
      fprintf(Stream, "%s \"%d\"\n", *(const char **)(v2 + 16), *(_DWORD *)(v2 + 28));
      result = _STL::_Rb_global<bool>::_M_increment(v2);
      v2 = result;
    }
    while ( result != dword_411178 );
  }
  return result;
}

