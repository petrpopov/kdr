// sub_404C30 @ 0x404c30   reasons: ['ea:0x404c30']
char __thiscall sub_404C30(int this, char *FileName)
{
  FILE *v3; // eax
  FILE *v4; // edi
  void *v6; // eax

  v3 = fopen(FileName, "rb");
  v4 = v3;
  if ( v3 != nullptr )
  {
    if ( sub_404B40(this, v3, FileName) != 0 )
    {
      fclose(v4);
      return 1;
    }
    else
    {
      fclose(v4);
      return 0;
    }
  }
  else
  {
    if ( *(_DWORD *)(this + 4) != 0 )
      operator delete[](*(void **)(this + 4));
    v6 = *(void **)(this + 8);
    *(_DWORD *)(this + 4) = 0;
    if ( v6 != nullptr )
      operator delete[](v6);
    *(_DWORD *)(this + 8) = 0;
    *(_DWORD *)(this + 12) = 0;
    *(_DWORD *)(this + 16) = 0;
    *(_DWORD *)(this + 20) = 2;
    return 0;
  }
}

