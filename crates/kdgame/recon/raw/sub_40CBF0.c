// sub_40CBF0 @ 0x40cbf0   reasons: ['ea:0x40CBF0']
_DWORD *__thiscall sub_40CBF0(_DWORD *this, _DWORD *a2)
{
  _DWORD *v3; // eax
  _DWORD *v4; // eax
  _DWORD *v5; // eax
  _DWORD *v6; // eax
  _DWORD *v7; // eax
  _DWORD *v8; // eax

  if ( *(_BYTE *)this != 0 )
  {
    *(this + 4) = *a2;
    *(this + 5) = a2[1];
    *(this + 6) = a2[2];
    *(this + 1) = *(this + 4);
    *(this + 2) = *(this + 5);
    *(this + 3) = *(this + 6);
    *(_BYTE *)this = 0;
    return this;
  }
  else
  {
    v3 = this + 1;
    if ( *((float *)this + 1) > *(float *)a2 )
      v3 = a2;
    *(this + 1) = *v3;
    v4 = this + 2;
    if ( *((float *)this + 2) > *((float *)a2 + 1) )
      v4 = a2 + 1;
    *(this + 2) = *v4;
    v5 = this + 3;
    if ( *((float *)this + 3) > *((float *)a2 + 2) )
      v5 = a2 + 2;
    *(this + 3) = *v5;
    v6 = this + 4;
    if ( *(float *)a2 > *((float *)this + 4) )
      v6 = a2;
    *(this + 4) = *v6;
    v7 = this + 5;
    if ( *((float *)a2 + 1) > *((float *)this + 5) )
      v7 = a2 + 1;
    *(this + 5) = *v7;
    v8 = this + 6;
    if ( *((float *)a2 + 2) > *((float *)this + 6) )
      v8 = a2 + 2;
    *(this + 6) = *v8;
    return this;
  }
}

