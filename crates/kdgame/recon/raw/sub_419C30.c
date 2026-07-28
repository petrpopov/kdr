// sub_419C30 @ 0x419c30   reasons: ['ea:0x419C30']
int __thiscall sub_419C30(_DWORD *this, unsigned int a2, __int64 a3, __int64 a4, __int64 a5)
{
  int v6; // edi
  int v7; // ecx
  int result; // eax
  _QWORD v9[3]; // [esp+4h] [ebp-1Ch] BYREF

  v6 = *(this + 1);
  v7 = v6 - *this;
  v9[0] = a3;
  v9[1] = a4;
  v9[2] = a5;
  if ( a2 >= v7 / 24 )
    return sub_418CD0(v6, a2 - v7 / 24, v9);
  result = sub_418400(v6, v6, *this + 24 * a2);
  *(this + 1) = result;
  return result;
}

