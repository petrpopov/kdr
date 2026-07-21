// sub_406460 @ 0x406460   reasons: ['str:\'%s "%f"\'']
int __cdecl sub_406460(FILE *Stream)
{
  int result; // eax
  int v2; // esi

  result = dword_411160;
  v2 = *(_DWORD *)(dword_411160 + 8);
  if ( v2 != dword_411160 )
  {
    do
    {
      fprintf(Stream, "%s \"%f\"\n", *(const char **)(v2 + 16), *(float *)(v2 + 28));
      result = _STL::_Rb_global<bool>::_M_increment(v2);
      v2 = result;
    }
    while ( result != dword_411160 );
  }
  return result;
}

