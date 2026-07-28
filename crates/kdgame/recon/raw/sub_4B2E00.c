// sub_4B2E00 @ 0x4b2e00   reasons: ["str:'lightmap'"]
_DWORD *__thiscall sub_4B2E00(_DWORD *this, char *Src)
{
  char *v3; // ecx
  int v4; // edx
  int v5; // esi
  char *v6; // ebx
  int v7; // eax
  char v8; // al
  char v9; // al
  int v10; // eax
  int v11; // eax
  int v12; // edx
  _QWORD *v13; // ecx
  _QWORD *v14; // eax
  int v15; // eax
  bool v16; // zf
  int v17; // eax
  char *v18; // ecx
  char *v19; // ebx
  int v20; // eax
  int v21; // eax
  int v22; // eax
  int v23; // eax
  bool v24; // al
  int v26; // [esp+14h] [ebp-24h]
  char *v27; // [esp+18h] [ebp-20h]
  int v28; // [esp+1Ch] [ebp-1Ch]
  char *v29; // [esp+20h] [ebp-18h]
  int v30; // [esp+24h] [ebp-14h]
  bool v31; // [esp+2Bh] [ebp-Dh]

  *this = &VShader::`vftable';
  _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(this + 1);
  _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(this + 4);
  sub_63FCE6(
    this + 69,
    12,
    40,
    _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>,
    _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::~basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>);
  memcpy(this + 461, Src, 0x10D4u);
  v31 = sub_48F550("system.video.lightmaps") == 0;
  byte_70E799 = sub_48F550("system.video.reflection") == 0;
  *(this + 419) = 0;
  *(this + 420) = 0;
  *(this + 421) = 0;
  *(this + 422) = 0;
  *(this + 423) = 0;
  *(this + 424) = 0;
  *(this + 425) = 0;
  *(this + 426) = 0;
  *(this + 427) = 0;
  *(this + 428) = 0;
  *(this + 429) = 0;
  *(this + 430) = 0;
  *(this + 431) = 0;
  *(this + 432) = 0;
  *(this + 433) = 0;
  *(this + 434) = 0;
  *(this + 435) = 0;
  *(this + 436) = 0;
  *(this + 437) = 0;
  *(this + 438) = 0;
  *(this + 439) = 0;
  *(this + 440) = 0;
  *(this + 441) = 0;
  *(this + 442) = 0;
  v3 = Src;
  *(this + 443) = 0;
  *(this + 444) = 0;
  *(this + 445) = 0;
  *(this + 446) = 0;
  *(this + 447) = 0;
  *(this + 448) = 0;
  *(this + 449) = 0;
  *(this + 450) = 0;
  *(this + 451) = 0;
  *(this + 452) = 0;
  *(this + 453) = 0;
  *(this + 454) = 0;
  *(this + 455) = 0;
  *(this + 456) = 0;
  *(this + 457) = 0;
  *(this + 458) = 0;
  *(this + 7) = *((_DWORD *)Src + 6);
  *(this + 9) = *((unsigned __int16 *)Src + 1);
  if ( (*(_WORD *)Src & 1) != 0 )
    *(this + 10) = 3;
  else
    *(this + 10) = ((*(_WORD *)Src & 2) != 0) + 1;
  v4 = 0;
  v5 = 0;
  v28 = 0;
  if ( *((int *)Src + 6) > 0 )
  {
    v6 = Src + 704;
    v27 = Src + 704;
    do
    {
      v7 = *((_DWORD *)v6 - 163);
      *(this + v5 + 59) = v7;
      if ( v31 && v7 == 3 )
      {
        --v5;
        --*(this + 7);
      }
      else
      {
        *((_BYTE *)this + v5 + 100) = 1;
        if ( *(_DWORD *)v6 == 0 )
        {
          v8 = *((_BYTE *)this + v5 + 100);
          if ( *((_DWORD *)v6 + 1) == 0 )
            v8 = 0;
          *((_BYTE *)this + v5 + 100) = v8;
        }
        if ( *(_DWORD *)v6 == 1 )
        {
          v9 = *((_BYTE *)this + v5 + 100);
          if ( *((_DWORD *)v6 + 1) == 2 )
            v9 = 0;
          *((_BYTE *)this + v5 + 100) = v9;
        }
        switch ( *((_DWORD *)v6 + 1) )
        {
          case 0:
          case 2:
            *(this + v5 + 32) = 1;
            break;
          case 1:
            *(this + v5 + 32) = 2;
            break;
          case 3:
            *(this + v5 + 32) = 9;
            break;
          case 4:
            *(this + v5 + 32) = 3;
            break;
          case 5:
            *(this + v5 + 32) = 5;
            break;
          case 6:
            *(this + v5 + 32) = 6;
            break;
          case 7:
            *(this + v5 + 32) = 4;
            break;
          case 8:
            *(this + v5 + 32) = 10;
            break;
          default:
            break;
        }
        switch ( *(_DWORD *)v6 )
        {
          case 0:
          case 2:
            *(this + v5 + 27) = 1;
            break;
          case 1:
            *(this + v5 + 27) = 2;
            break;
          case 3:
            *(this + v5 + 27) = 9;
            break;
          case 4:
            *(this + v5 + 27) = 3;
            break;
          case 5:
            *(this + v5 + 27) = 5;
            break;
          case 6:
            *(this + v5 + 27) = 6;
            break;
          case 7:
            *(this + v5 + 27) = 4;
            break;
          case 8:
            *(this + v5 + 27) = 10;
            break;
          default:
            break;
        }
        v10 = *((_DWORD *)v6 - 1);
        *(this + v5 + 199) = v10;
        *(this + v5 + 194) = (unsigned int)(v10 - 2) > 2 ? 0 : 3;
        v11 = *((_DWORD *)v6 + 14);
        v12 = 0;
        *(this + v5 + 204) = v11;
        if ( v11 > 0 )
        {
          v13 = v6 + 60;
          v14 = this + 30 * v5 + 209;
          do
          {
            *v14 = *v13;
            v14[1] = v13[1];
            v14[2] = v13[2];
            ++v12;
            v13 += 3;
            v14 += 3;
          }
          while ( v12 < *(this + v5 + 204) );
        }
        v15 = 3 * v5;
        *(_QWORD *)(this + 2 * v15 + 359) = *((_QWORD *)v6 + 1);
        *(_QWORD *)(this + 2 * v15 + 361) = *((_QWORD *)v6 + 2);
        *(_QWORD *)(this + 2 * v15 + 363) = *((_QWORD *)v6 + 3);
        *(_QWORD *)(this + 2 * v15 + 389) = *((_QWORD *)v6 + 4);
        *(_QWORD *)(this + 2 * v15 + 391) = *((_QWORD *)v6 + 5);
        *(_QWORD *)(this + 2 * v15 + 393) = *((_QWORD *)v6 + 6);
        *(this + v5 + 59) = *((_DWORD *)v6 - 163);
        v16 = *(this + v5 + 59) == 3;
        *(this + v5 + 64) = *((_DWORD *)v6 - 168);
        if ( v16 )
          v17 = 0;
        else
          v17 = *((_DWORD *)v6 - 167);
        *(this + v5 + 54) = v17;
        v30 = 0;
        if ( v17 > 0 )
        {
          v18 = v6 - 648;
          v29 = v6 - 648;
          v19 = (char *)(this + 24 * v5 + 69);
          do
          {
            _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::operator=(v19, v18);
            v26 = _STL::char_traits<char>::length("_absent_");
            if ( _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::size(v19) == v26 )
            {
              v20 = _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::data(v19, "_absent_", v26);
              if ( _STL::char_traits<char>::compare(v20) == 0 )
                *(this + v5 + 59) = 0;
            }
            v18 = v29 + 80;
            v19 += 12;
            ++v30;
            v29 += 80;
          }
          while ( v30 < *(this + v5 + 54) );
          v6 = v27;
        }
        switch ( *(this + v5 + 59) )
        {
          case 0:
          case 2:
          case 3:
          case 4:
            *(this + v5 + 189) = 3;
            break;
          case 1:
            *(this + v5 + 189) = 1;
            break;
          default:
            break;
        }
        v3 = Src;
        *(this + v5 + 20) = *((_DWORD *)Src + 10);
        v21 = *((_DWORD *)v6 - 165);
        if ( v21 != 0 )
        {
          if ( v21 == 1 )
            *(this + v5 + 49) = 2;
          else
            *(this + v5 + 49) = 3;
        }
        else
        {
          *(this + v5 + 49) = 1;
        }
        v22 = *(_DWORD *)&Src[856 * v5 + 696];
        if ( v22 != 0 )
        {
          v23 = v22 - 1;
          if ( v23 != 0 )
          {
            if ( v23 == 1 )
              *(this + v5 + 11) = 8;
          }
          else
          {
            *(this + v5 + 11) = 3;
          }
        }
        else
        {
          *(this + v5 + 11) = 4;
        }
        v24 = (*(v6 - 676) & 8) != 0 || *((_BYTE *)this + 100) == 0 && v5 == 0;
        *((_BYTE *)this + v5 + 74) = v24;
        *((_BYTE *)this + v5 + 148) = *((_DWORD *)v6 - 164) != 0;
        switch ( *((_DWORD *)v6 - 164) )
        {
          case 1:
            *(this + v5 + 44) = 5;
            *(this + v5 + 39) = 0;
            break;
          case 2:
            *(this + v5 + 44) = 7;
            *(this + v5 + 39) = 128;
            break;
          case 3:
            *(this + v5 + 44) = 2;
            *(this + v5 + 39) = 128;
            break;
          default:
            break;
        }
        v4 = v28;
        *((_BYTE *)this + v5 + 64) = (*(v6 - 676) & 0x40) != 0;
        *((_BYTE *)this + v5 + 69) = (unsigned __int8)*(v6 - 676) >> 7;
      }
      ++v4;
      v6 += 856;
      ++v5;
      v28 = v4;
      v27 = v6;
    }
    while ( v4 < *((_DWORD *)v3 + 6) );
  }
  *((_BYTE *)this + 1841) = *((_BYTE *)this + 100);
  *((_BYTE *)this + 1840) = 0;
  *(this + 8) = sub_4B3880(this);
  return this;
}

