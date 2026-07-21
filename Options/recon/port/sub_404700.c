// sub_404700 @ 0x404700   reasons: ['ea:0x404700']
_QWORD *__thiscall sub_404700(_DWORD *this, _QWORD *a2)
{
  _QWORD *v2; // edx
  _QWORD *result; // eax
  char v4; // [esp+1h] [ebp-1h] BYREF

  v4 = HIBYTE(this);
  v2 = (_QWORD *)*(this + 1);
  if ( v2 == (_QWORD *)*(this + 2) )
    return (_QWORD *)sub_4044B0(v2, a2, &v4, 1, 1);
  if ( v2 != nullptr )
  {
    result = a2;
    *v2 = *a2;
    v2[1] = a2[1];
  }
  *(this + 1) += 16;
  return result;
}

