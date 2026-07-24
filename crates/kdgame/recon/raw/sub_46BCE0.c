// sub_46BCE0 @ 0x46bce0   reasons: ["str:'mainmenu_no_film'"]
int __thiscall sub_46BCE0(_BYTE *this, int *a2)
{
  _BYTE *v2; // edi
  _DWORD *v3; // eax
  int v4; // edi
  int v5; // esi
  int v6; // ecx
  int result; // eax
  int v8; // eax
  _BYTE *v9; // esi
  int v10; // eax
  int v11; // ecx
  int v12; // eax
  int v13; // esi
  int v14; // eax
  int v15; // eax
  int v16; // eax
  int v17; // edx
  void *v18; // eax
  int v19; // esi
  int v20; // eax
  int v21; // esi
  int v22; // eax
  void *v23; // eax
  int *v24; // eax
  int v25; // edx
  int v26; // ecx
  int v27; // eax
  int v28; // eax
  int v29; // eax
  void *v30; // eax
  int v31; // ecx
  unsigned int v32; // esi
  void *v33; // eax
  int v34; // eax
  int v35; // ecx
  int v36; // eax
  int v37; // eax
  int v38; // esi
  int v39; // [esp+0h] [ebp-234h]
  int v40; // [esp+4h] [ebp-230h]
  BOOL v41; // [esp+8h] [ebp-22Ch]
  BOOL v42; // [esp+8h] [ebp-22Ch]
  _DWORD v43[25]; // [esp+1Ch] [ebp-218h] BYREF
  char v44[12]; // [esp+80h] [ebp-1B4h] BYREF
  _BYTE v45[12]; // [esp+8Ch] [ebp-1A8h] BYREF
  _BYTE v46[12]; // [esp+98h] [ebp-19Ch] BYREF
  _BYTE v47[12]; // [esp+A4h] [ebp-190h] BYREF
  _BYTE v48[12]; // [esp+B0h] [ebp-184h] BYREF
  _BYTE v49[12]; // [esp+BCh] [ebp-178h] BYREF
  void **v50; // [esp+C8h] [ebp-16Ch] BYREF
  int v51; // [esp+CCh] [ebp-168h]
  void **pExceptionObject; // [esp+D0h] [ebp-164h] BYREF
  int v53; // [esp+D4h] [ebp-160h]
  int v54; // [esp+D8h] [ebp-15Ch]
  int v55; // [esp+DCh] [ebp-158h] BYREF
  int v56; // [esp+E0h] [ebp-154h]
  int v57; // [esp+E4h] [ebp-150h]
  void *v58; // [esp+E8h] [ebp-14Ch]
  BOOL v59; // [esp+ECh] [ebp-148h]
  void **v60; // [esp+F0h] [ebp-144h] BYREF
  int v61; // [esp+F4h] [ebp-140h]
  void **v62; // [esp+F8h] [ebp-13Ch]
  int v63; // [esp+FCh] [ebp-138h]
  int v64; // [esp+100h] [ebp-134h]
  int v65; // [esp+104h] [ebp-130h]
  int v66; // [esp+108h] [ebp-12Ch]
  int v67; // [esp+10Ch] [ebp-128h]
  _BYTE *v68; // [esp+110h] [ebp-124h]
  char v69; // [esp+116h] [ebp-11Eh] BYREF
  char v70; // [esp+117h] [ebp-11Dh] BYREF
  unsigned int v71; // [esp+118h] [ebp-11Ch]
  char v72; // [esp+11Fh] [ebp-115h] BYREF
  CHAR Buffer[260]; // [esp+120h] [ebp-114h] BYREF
  int v74; // [esp+230h] [ebp-4h]

  v2 = this;
  v68 = this;
  v3 = (_DWORD *)sub_4AED20(dword_70E708);
  v60 = &DDFrame::VideoMode::`vftable';
  v61 = v3[4];
  v62 = (void **)v3[5];
  v63 = v3[6];
  v64 = v3[7];
  v65 = v3[8];
  v66 = v3[9];
  v67 = v3[10];
  v74 = 0;
  v72 = 0;
  v59 = sub_48F550("system.video.triple") != 0;
  v71 = 0;
  if ( (a2[1] - *a2) / 12 != 0 )
  {
    v4 = *a2;
    v5 = 0;
    do
    {
      sub_40C880(v4 + v5);
      v4 = *a2;
      v6 = a2[1];
      ++v71;
      v5 += 12;
    }
    while ( v71 < (v6 - v4) / 12 );
    v2 = v68;
  }
  result = sub_43D2D0("-nofilms");
  if ( (_BYTE)result == 0 )
  {
    if ( v67 == 0 )
    {
      v72 = 1;
      if ( sub_48F550("system.video.windowed") == 0 || (unsigned __int8)sub_43D2D0("-fs") != 0 )
      {
        v61 = sub_48F550("system.video.driver");
        v62 = (void **)sub_48F550("system.video.device");
        v63 = 800;
        v64 = 600;
        v65 = sub_48F550("system.video.bpp");
        v66 = sub_48F550("system.video.freq");
        v67 = 2;
      }
      else
      {
        v61 = sub_48F550("system.video.driver");
        v62 = (void **)sub_48F550("system.video.device");
        v63 = 800;
        v64 = 600;
        v65 = sub_48F550("system.video.bpp");
        v66 = 0;
        v67 = 1;
      }
    }
    if ( (unsigned __int8)Muffle::ISound::isInitialized() != 0 )
    {
      v8 = Muffle::ISound::instance();
      (*(void (__thiscall **)(int, _DWORD, int))(*(_DWORD *)v8 + 52))(v8, 0, 1);
    }
    sub_4AED20(dword_70E708);
    v9 = (_BYTE *)sub_48E240(0);
    v68 = v9;
    if ( v9 != nullptr )
      (*(void (__thiscall **)(int))(*(_DWORD *)dword_70E708 + 16))(dword_70E708);
    v10 = sub_4AED20(dword_70E708);
    if ( sub_48DF90(v10) == 0 )
    {
      sub_4AED20(dword_70E708);
      sub_48DF60(v67);
    }
    v11 = a2[1] - *a2;
    v71 = 0;
    if ( v11 / 12 != 0 )
    {
      do
      {
        if ( v2[4] != 0 )
          break;
        memset(Buffer, 0, sizeof(Buffer));
        GetCurrentDirectoryA(0x104u, Buffer);
        v12 = _STL::allocator<char>::allocator<char>(&v70);
        LOBYTE(v74) = 1;
        v13 = _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(
                v47,
                "\\Video\\",
                v12);
        LOBYTE(v74) = 2;
        v14 = _STL::allocator<char>::allocator<char>(&v69);
        LOBYTE(v74) = 3;
        v15 = _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(
                v45,
                Buffer,
                v14);
        LOBYTE(v74) = 4;
        v16 = sub_404050(v48, v15, v13);
        v17 = *a2;
        LOBYTE(v74) = 5;
        sub_404050(v49, v16, v17 + 12 * v71);
        LOBYTE(v74) = 7;
        _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::~basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(v48);
        LOBYTE(v74) = 8;
        _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::~basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(v45);
        LOBYTE(v74) = 9;
        _STL::allocator<char>::~allocator<char>(&v69);
        LOBYTE(v74) = 10;
        _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::~basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(v47);
        LOBYTE(v74) = 11;
        _STL::allocator<char>::~allocator<char>(&v70);
        if ( dword_70EC3C == 0 )
        {
          v18 = operator new(8u);
          v58 = v18;
          LOBYTE(v74) = 12;
          if ( v18 != nullptr )
            v19 = sub_4BD100(v18);
          else
            v19 = 0;
          LOBYTE(v74) = 11;
          dword_70EC3C = v19;
        }
        v20 = _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::c_str(v49);
        if ( (unsigned __int8)sub_4BD190(v20) == 0 )
        {
          v37 = _STL::allocator<char>::allocator<char>(&v72);
          LOBYTE(v74) = 19;
          _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(
            v46,
            "mainmenu_no_film",
            v37);
          LOBYTE(v74) = 20;
          v38 = sub_5230E0(v44, v46);
          LOBYTE(v74) = 21;
          std::exception::exception((std::exception *)&pExceptionObject);
          LOBYTE(v74) = 22;
          pExceptionObject = &mll::debug::exception::`vftable';
          _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(
            &v55,
            v38);
          LOBYTE(v74) = 23;
          sub_403B20(v39, v40);
          LOBYTE(v74) = 21;
          pExceptionObject = &CasusImprovisus::`vftable';
          CxxThrowException(&pExceptionObject, (_ThrowInfo *)&_TI3_AVCasusImprovisus__);
        }
        v21 = v67;
        if ( v67 == 1 )
        {
          v22 = dword_70EC3C;
          if ( dword_70EC3C == 0 )
          {
            v23 = operator new(8u);
            v58 = v23;
            LOBYTE(v74) = 13;
            if ( v23 != nullptr )
              v22 = sub_4BD100(v23);
            else
              v22 = 0;
            v21 = v67;
            dword_70EC3C = v22;
          }
          v24 = *(int **)(v22 + 4);
          v25 = v24[1];
          v26 = *v24;
          v51 = v61;
          pExceptionObject = v62;
          v55 = v65;
          v50 = &DDFrame::VideoMode::`vftable';
          v53 = v26;
          v54 = v25;
          v56 = v66;
          v57 = v21;
          LOBYTE(v74) = 15;
        }
        else
        {
          v51 = v61;
          pExceptionObject = v62;
          v55 = v65;
          v50 = &DDFrame::VideoMode::`vftable';
          v53 = 800;
          v54 = 600;
          v56 = v66;
          v57 = v67;
          LOBYTE(v74) = 16;
        }
        v41 = v59;
        sub_4AED20(dword_70E708);
        sub_48E250((char)&v50, v41);
        LOBYTE(v74) = 11;
        memset(v43, 0, sizeof(v43));
        v43[0] = 100;
        v27 = sub_4928F0();
        (*(void (__stdcall **)(int, _DWORD, _DWORD, _DWORD, int, _DWORD *))(*(_DWORD *)v27 + 20))(
          v27,
          0,
          0,
          0,
          1024,
          v43);
        v28 = sub_4AED20(dword_70E708);
        sub_48E4C0(v28);
        sub_4AED20(dword_70E708);
        sub_48E240(v2);
        while ( 1 )
        {
          v29 = dword_70EC3C;
          if ( dword_70EC3C == 0 )
          {
            v30 = operator new(8u);
            v58 = v30;
            LOBYTE(v74) = 17;
            if ( v30 != nullptr )
              v29 = sub_4BD100(v30);
            else
              v29 = 0;
            LOBYTE(v74) = 11;
            dword_70EC3C = v29;
          }
          v31 = *(_DWORD *)(v29 + 4);
          if ( v31 == 0 || *(_DWORD *)(v31 + 12) == *(_DWORD *)(v31 + 8) - 1 )
            break;
          (*((void (__thiscall **)(_BYTE *))v2 + 2))(v2);
          if ( byte_70DCC1 != 0 )
          {
            byte_70DCC1 = 0;
LABEL_47:
            v29 = dword_70EC3C;
            break;
          }
          if ( byte_70DC89 != 0 )
          {
            byte_70DC89 = 0;
            v29 = dword_70EC3C;
            v32 = ((int)((unsigned __int64)(715827883LL * (a2[1] - *a2)) >> 32) >> 1)
                + ((unsigned int)((unsigned __int64)(715827883LL * (a2[1] - *a2)) >> 32) >> 31)
                - 1;
            goto LABEL_49;
          }
          if ( v2[4] != 0 )
            goto LABEL_47;
        }
        v32 = v71;
LABEL_49:
        if ( v29 == 0 )
        {
          v33 = operator new(8u);
          v58 = v33;
          LOBYTE(v74) = 18;
          if ( v33 != nullptr )
            v29 = sub_4BD100(v33);
          else
            v29 = 0;
          LOBYTE(v74) = 11;
          dword_70EC3C = v29;
        }
        sub_4BD150(v29);
        if ( v32 == ((int)((unsigned __int64)(715827883LL * (a2[1] - *a2)) >> 32) >> 1)
                  + ((unsigned int)((unsigned __int64)(715827883LL * (a2[1] - *a2)) >> 32) >> 31)
                  - 1
          && v72 == 0 )
        {
          v42 = v59;
          sub_4AED20(dword_70E708);
          sub_48E250((char)&v60, v42);
          v34 = sub_4AED20(dword_70E708);
          sub_48E4C0(v34);
        }
        LOBYTE(v74) = 0;
        _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::~basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(v49);
        v35 = a2[1] - *a2;
        v71 = v32 + 1;
      }
      while ( v32 + 1 < v35 / 12 );
      v9 = v68;
    }
    sub_4AED20(dword_70E708);
    sub_48E240(v9);
    if ( v9 != nullptr )
      (*(void (__thiscall **)(int))(*(_DWORD *)dword_70E708 + 20))(dword_70E708);
    result = Muffle::ISound::isInitialized();
    if ( (_BYTE)result != 0 )
    {
      v36 = Muffle::ISound::instance();
      return (*(int (__thiscall **)(int, _DWORD, _DWORD))(*(_DWORD *)v36 + 52))(v36, 0, 0);
    }
  }
  return result;
}

