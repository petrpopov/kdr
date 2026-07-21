// sub_406510 @ 0x406510   reasons: ['str:\'%s "%s"\'']
int __cdecl sub_406510(FILE *Stream)
{
  int result; // eax
  int v2; // esi

  result = dword_411184;
  v2 = *(_DWORD *)(dword_411184 + 8);
  if ( v2 != dword_411184 )
  {
    do
    {
      fprintf(Stream, "%s \"%s\"\n", *(const char **)(v2 + 16), *(const char **)(v2 + 28));
      result = _STL::_Rb_global<bool>::_M_increment(v2);
      v2 = result;
    }
    while ( result != dword_411184 );
  }
  return result;
}

