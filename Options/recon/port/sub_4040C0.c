// sub_4040C0 @ 0x4040c0   reasons: ['ea:0x4040C0']
int __stdcall sub_4040C0(_DWORD *a1, int a2)
{
  int v2; // ecx
  _QWORD *v3; // eax
  __int64 v5; // [esp+0h] [ebp-10h] BYREF
  __int64 v6; // [esp+8h] [ebp-8h]

  LODWORD(v5) = a1[3];
  HIDWORD(v5) = a1[2];
  LODWORD(v6) = a1[21];
  v2 = a2 + 808;
  HIDWORD(v6) = a1[6];
  v3 = *(_QWORD **)(a2 + 812);
  if ( v3 == *(_QWORD **)(a2 + 816) )
  {
    sub_4044B0(v3, &v5, (char *)&a1 + 3, 1, 1);
    return 1;
  }
  else
  {
    if ( v3 != nullptr )
    {
      *v3 = v5;
      v3[1] = v6;
    }
    *(_DWORD *)(v2 + 4) += 16;
    return 1;
  }
}

