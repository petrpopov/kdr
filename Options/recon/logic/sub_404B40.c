// sub_404B40 @ 0x404b40   reasons: ['ea:0x404b40']
char __thiscall sub_404B40(int this, FILE *Stream, const char *a3)
{
  void *v4; // eax
  void *v5; // eax
  const char *v6; // esi
  _BYTE *v7; // eax
  char v8; // cl

  if ( *(_DWORD *)(this + 4) != 0 )
    operator delete[](*(void **)(this + 4));
  v4 = *(void **)(this + 8);
  *(_DWORD *)(this + 4) = 0;
  if ( v4 != nullptr )
    operator delete[](v4);
  *(_DWORD *)(this + 8) = 0;
  *(_DWORD *)(this + 12) = 0;
  *(_DWORD *)(this + 16) = 0;
  *(_DWORD *)(this + 20) = 2;
  fseek(Stream, 0, 2);
  *(_DWORD *)(this + 12) = ftell(Stream);
  rewind(Stream);
  if ( *(_DWORD *)(this + 12) == 0 )
    return 0;
  v5 = (void *)sub_40A82A(*(_DWORD *)(this + 12));
  *(_DWORD *)(this + 8) = v5;
  if ( v5 == nullptr || fread(v5, *(_DWORD *)(this + 12), 1u, Stream) == 0 )
    return 0;
  v6 = a3;
  if ( a3 != nullptr )
  {
    v7 = (_BYTE *)sub_40A82A(strlen(a3) + 1);
    *(_DWORD *)(this + 4) = v7;
    do
    {
      v8 = *v6;
      *v7++ = *v6++;
    }
    while ( v8 != 0 );
  }
  *(_DWORD *)(this + 20) = 3;
  return 1;
}

