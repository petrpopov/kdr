// sub_41EF70 @ 0x41ef70   reasons: ['ea:0x41EF70']
int __thiscall sub_41EF70(_DWORD *this)
{
  int v2; // ebx
  int v3; // eax
  int v4; // eax
  char *v5; // eax
  _DWORD *v6; // eax
  int v7; // eax
  int v8; // eax
  int v9; // eax
  int v10; // eax
  int v11; // eax
  int v12; // eax
  int v13; // eax
  int v14; // eax
  int v15; // eax
  int v16; // eax
  int v17; // eax
  int v18; // eax
  int v19; // eax
  int *v20; // esi
  int v21; // eax
  int v22; // eax
  int v23; // esi
  int v24; // eax
  int v25; // eax
  int v26; // eax
  int v27; // eax
  int v28; // eax
  void (__thiscall ***v29)(_DWORD, int); // eax
  void (__thiscall ***v30)(_DWORD, int); // ecx
  int v31; // eax
  int v32; // eax
  int v33; // eax
  int v34; // eax
  int v35; // eax
  int v36; // eax
  int v37; // eax
  int v38; // eax
  int v39; // eax
  int v40; // eax
  int v41; // eax
  int v42; // eax
  int v43; // eax
  int v45; // eax
  int v46; // esi
  int v47; // [esp+E0h] [ebp-380h]
  int v48; // [esp+E8h] [ebp-378h]
  __int64 v49; // [esp+F0h] [ebp-370h]
  int v50; // [esp+F0h] [ebp-370h]
  int v51; // [esp+F4h] [ebp-36Ch]
  int v52; // [esp+F4h] [ebp-36Ch]
  int v53; // [esp+F4h] [ebp-36Ch]
  int v54; // [esp+F8h] [ebp-368h]
  int v55; // [esp+F8h] [ebp-368h]
  int v56; // [esp+F8h] [ebp-368h]
  int v57; // [esp+F8h] [ebp-368h]
  int v58; // [esp+F8h] [ebp-368h]
  int v59; // [esp+F8h] [ebp-368h]
  _BYTE v60[104]; // [esp+108h] [ebp-358h] BYREF
  _DWORD v61[21]; // [esp+170h] [ebp-2F0h] BYREF
  _BYTE v62[4]; // [esp+1C4h] [ebp-29Ch] BYREF
  int v63; // [esp+1C8h] [ebp-298h]
  _BYTE v64[4]; // [esp+1D8h] [ebp-288h] BYREF
  int v65; // [esp+1DCh] [ebp-284h]
  _BYTE v66[4]; // [esp+1ECh] [ebp-274h] BYREF
  int v67; // [esp+1F0h] [ebp-270h]
  _BYTE v68[4]; // [esp+200h] [ebp-260h] BYREF
  int v69; // [esp+204h] [ebp-25Ch]
  int v70[3]; // [esp+214h] [ebp-24Ch] BYREF
  _BYTE v71[12]; // [esp+220h] [ebp-240h] BYREF
  _BYTE v72[12]; // [esp+22Ch] [ebp-234h] BYREF
  _DWORD *v73; // [esp+238h] [ebp-228h]
  int v74[3]; // [esp+23Ch] [ebp-224h] BYREF
  void **pExceptionObject; // [esp+248h] [ebp-218h] BYREF
  _BYTE v76[4]; // [esp+24Ch] [ebp-214h] BYREF
  int v77; // [esp+250h] [ebp-210h]
  _BYTE v78[12]; // [esp+254h] [ebp-20Ch] BYREF
  _BYTE v79[16]; // [esp+260h] [ebp-200h] BYREF
  _BYTE v80[12]; // [esp+270h] [ebp-1F0h] BYREF
  int v81; // [esp+27Ch] [ebp-1E4h]
  _BYTE v82[12]; // [esp+280h] [ebp-1E0h] BYREF
  int v83[3]; // [esp+28Ch] [ebp-1D4h] BYREF
  char v84; // [esp+29Ah] [ebp-1C6h] BYREF
  char v85; // [esp+29Bh] [ebp-1C5h] BYREF
  void *v86; // [esp+29Ch] [ebp-1C4h]
  int v87[3]; // [esp+2A0h] [ebp-1C0h] BYREF
  char v88; // [esp+2ADh] [ebp-1B3h] BYREF
  char v89; // [esp+2AEh] [ebp-1B2h] BYREF
  char v90; // [esp+2AFh] [ebp-1B1h] BYREF
  _BYTE v91[208]; // [esp+2B0h] [ebp-1B0h] BYREF
  _BYTE v92[208]; // [esp+380h] [ebp-E0h] BYREF
  int v93; // [esp+45Ch] [ebp-4h]

  v2 = 0;
  v81 = 0;
  if ( (dword_70C0E8 & 1) == 0 )
  {
    dword_70C0E8 |= 1u;
    sub_41C210();
    v93 = -1;
  }
  *((_WORD *)this + 1134) = 257;
  *((_BYTE *)this + 2268) = sub_48F550("game.dynamic_lights") != 0;
  *((_BYTE *)this + 2269) = sub_48F550("game.marks_on_walls") != 0;
  v3 = sub_404920((int)v70, "maps/", (int)(this + 1));
  v93 = 1;
  sub_404100((int)v74, v3, ".mllev");
  LOBYTE(v93) = 3;
  _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::~basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(v70);
  v4 = sub_403F60();
  (*(void (__thiscall **)(int, _BYTE *, _DWORD *))(*(_DWORD *)v4 + 40))(v4, v80, this + 1);
  LOBYTE(v93) = 4;
  _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(
    v72,
    v74);
  LOBYTE(v93) = 5;
  v5 = (char *)_STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::c_str(v74);
  v6 = (_DWORD *)sub_4AAE60(v5, v54);
  v86 = v6;
  v73 = v6;
  LOBYTE(v93) = 6;
  if ( v6 == nullptr || v6[7] == 0 )
  {
    _STL::basic_ostringstream<char,_STL::char_traits<char>,_STL::allocator<char>>::basic_ostringstream<char,_STL::char_traits<char>,_STL::allocator<char>>(
      v91,
      16,
      1);
    LOBYTE(v93) = 7;
    _STL::basic_ostream<char,_STL::char_traits<char>>::_M_put_nowiden(v91, "Cannot load level [");
    v45 = sub_4020D0(v91, this + 1);
    _STL::basic_ostream<char,_STL::char_traits<char>>::_M_put_nowiden(v45, "]");
    v46 = _STL::basic_ostringstream<char,_STL::char_traits<char>,_STL::allocator<char>>::str(v91);
    LOBYTE(v93) = 8;
    std::exception::exception((std::exception *)&pExceptionObject);
    LOBYTE(v93) = 9;
    pExceptionObject = &mll::debug::exception::`vftable';
    _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(
      v78,
      v46);
    LOBYTE(v93) = 10;
    sub_403B20(v47, v70);
    LOBYTE(v93) = 8;
    pExceptionObject = &CasusImprovisus::`vftable';
    CxxThrowException(&pExceptionObject, (_ThrowInfo *)&_TI3_AVCasusImprovisus__);
  }
  _STL::basic_streambuf<char,_STL::char_traits<char>>::basic_streambuf<char,_STL::char_traits<char>>(v61, v55);
  v61[0] = &PoL::VFileBuf::`vftable';
  v56 = *((_DWORD *)v86 + 4) + *((_DWORD *)v86 + 7);
  v51 = *((_DWORD *)v86 + 4);
  LOBYTE(v93) = 11;
  _STL::basic_streambuf<char,_STL::char_traits<char>>::setg(v61);
  LOBYTE(v93) = 12;
  _STL::basic_istream<char,_STL::char_traits<char>>::basic_istream<char,_STL::char_traits<char>>(v60);
  LOBYTE(v93) = 13;
  v7 = _STL::allocator<char>::allocator<char>(&v89);
  LOBYTE(v93) = 14;
  _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(
    v82,
    "ld_loadlevel",
    v7);
  LOBYTE(v93) = 15;
  v8 = sub_5230E0(v87, v82);
  LOBYTE(v93) = 16;
  sub_40F1D0(v8, v80);
  LOBYTE(v93) = 15;
  _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::~basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(v87);
  LOBYTE(v93) = 14;
  _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::~basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(v82);
  LOBYTE(v93) = 13;
  _STL::allocator<char>::~allocator<char>(&v89);
  sub_40F1A0(qword_70C0A8, HIDWORD(qword_70C0A8));
  sub_40F180(0);
  v9 = _STL::allocator<char>::allocator<char>(&v89);
  LOBYTE(v93) = 17;
  _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(
    v82,
    "shaders.sys/effects.shader",
    v9);
  LOBYTE(v93) = 18;
  v10 = sub_403F60();
  (*(void (__thiscall **)(int, _BYTE *, _DWORD))(*(_DWORD *)v10 + 28))(v10, v82, 0);
  sub_497750(v61, 1);
  LOBYTE(v93) = 17;
  _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::~basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(v82);
  LOBYTE(v93) = 13;
  _STL::allocator<char>::~allocator<char>(&v89);
  sub_40F180(1051260355);
  v11 = _STL::allocator<char>::allocator<char>(&v89);
  LOBYTE(v93) = 19;
  _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(
    v82,
    "shaders.sys/units.shader",
    v11);
  LOBYTE(v93) = 20;
  v12 = sub_403F60();
  (*(void (__thiscall **)(int, _BYTE *, _DWORD))(*(_DWORD *)v12 + 28))(v12, v82, 0);
  sub_497750(v51, v51);
  LOBYTE(v93) = 19;
  _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::~basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(v82);
  LOBYTE(v93) = 13;
  _STL::allocator<char>::~allocator<char>(&v89);
  sub_40F180(1059648963);
  v86 = (void *)sub_403F60();
  if ( (dword_70C0A4 & 1) == 0 )
  {
    dword_70C0A4 |= 1u;
    LOBYTE(v93) = 21;
    sub_41BB20(v56);
    sub_63FB77(sub_67DCF0);
    LOBYTE(v93) = 13;
  }
  v49 = (unsigned int)sub_421F30(v87, this + 1);
  v13 = *(_DWORD *)v86;
  LOBYTE(v93) = 22;
  (*(void (__thiscall **)(void *))(v13 + 28))(v86);
  sub_497750(v49, HIDWORD(v49));
  LOBYTE(v93) = 13;
  _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::~basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(v87);
  sub_40F180(1065353216);
  v14 = _STL::allocator<char>::allocator<char>(&v89);
  LOBYTE(v93) = 23;
  _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(
    v82,
    "ld_loadlevelgeom",
    v14);
  LOBYTE(v93) = 24;
  v15 = sub_5230E0(v87, v82);
  LOBYTE(v93) = 25;
  sub_40F1D0(v15, v80);
  LOBYTE(v93) = 24;
  _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::~basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(v87);
  LOBYTE(v93) = 23;
  _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::~basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(v82);
  LOBYTE(v93) = 13;
  _STL::allocator<char>::~allocator<char>(&v89);
  sub_40F1A0(qword_70C0B0, HIDWORD(qword_70C0B0));
  sub_40F180(0);
  sub_4108D0(v60);
  LOBYTE(v93) = 26;
  v16 = _STL::allocator<char>::allocator<char>(&v85);
  LOBYTE(v93) = 27;
  _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(
    v71,
    "basis",
    v16);
  LOBYTE(v93) = 28;
  v17 = _STL::allocator<char>::allocator<char>(&v89);
  LOBYTE(v93) = 29;
  _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(
    v82,
    "general",
    v17);
  LOBYTE(v93) = 30;
  sub_411860(v64, v82);
  LOBYTE(v93) = 31;
  sub_411720(v66, v71);
  LOBYTE(v93) = 33;
  if ( v65 != 0 )
    sub_411DA0();
  LOBYTE(v93) = 34;
  _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::~basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(v82);
  LOBYTE(v93) = 35;
  _STL::allocator<char>::~allocator<char>(&v89);
  LOBYTE(v93) = 36;
  _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::~basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(v71);
  LOBYTE(v93) = 37;
  _STL::allocator<char>::~allocator<char>(&v85);
  sub_40F180(1036831949);
  v18 = *(_DWORD *)sub_411640(v68);
  LOBYTE(v93) = 38;
  sub_418890(v18 + 248, this + 7);
  LOBYTE(v93) = 37;
  if ( v69 != 0 )
    sub_411DA0();
  sub_40F180(1050253722);
  _STL::basic_ostringstream<char,_STL::char_traits<char>,_STL::allocator<char>>::basic_ostringstream<char,_STL::char_traits<char>,_STL::allocator<char>>(
    v92,
    16,
    1);
  LOBYTE(v93) = 39;
  _STL::basic_ostream<char,_STL::char_traits<char>>::_M_put_nowiden(v92, "shaders/");
  v19 = sub_4020D0(v92, this + 1);
  _STL::basic_ostream<char,_STL::char_traits<char>>::_M_put_nowiden(v19, ".shader");
  v20 = (int *)sub_403F60();
  v48 = _STL::basic_ostringstream<char,_STL::char_traits<char>,_STL::allocator<char>>::str(v92);
  v21 = *v20;
  LOBYTE(v93) = 40;
  (*(void (__thiscall **)(int *, int, int))(v21 + 28))(v20, v48, 1);
  sub_497750(v50, v52);
  LOBYTE(v93) = 39;
  _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::~basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(v87);
  sub_40F180(1056964608);
  v22 = sub_403F60();
  v23 = *this;
  v24 = (*(int (__thiscall **)(int))(*(_DWORD *)v22 + 28))(v22);
  (*(void (__thiscall **)(_DWORD *, int))(v23 + 44))(this, v24);
  sub_40F180(1065353216);
  v25 = _STL::allocator<char>::allocator<char>(&v90);
  LOBYTE(v93) = 41;
  _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(
    v83,
    "ld_loadlevelpass",
    v25);
  LOBYTE(v93) = 42;
  v26 = sub_5230E0(v87, v83);
  LOBYTE(v93) = 43;
  sub_40F1D0(v26, v80);
  LOBYTE(v93) = 42;
  _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::~basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(v87);
  LOBYTE(v93) = 41;
  _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::~basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(v83);
  LOBYTE(v93) = 39;
  _STL::allocator<char>::~allocator<char>(&v90);
  sub_40F1A0(qword_70C0B8, HIDWORD(qword_70C0B8));
  sub_40F180(0);
  v86 = operator new(0x5Cu);
  LOBYTE(v93) = 44;
  if ( v86 != nullptr )
  {
    v27 = sub_404920((int)v83, "models/", (int)(this + 1));
    LOBYTE(v93) = 45;
    v81 = 1;
    v28 = sub_404100((int)v87, v27, ".grid");
    v2 = 3;
    v93 = 46;
    v81 = 3;
    v29 = (void (__thiscall ***)(_DWORD, int))sub_40E520(v28);
  }
  else
  {
    v29 = nullptr;
  }
  v86 = v29;
  v30 = (void (__thiscall ***)(_DWORD, int))*(this + 59);
  v93 = 48;
  if ( v29 != v30 && v30 != nullptr )
  {
    (**v30)(v30, 1);
    v29 = (void (__thiscall ***)(_DWORD, int))v86;
  }
  *(this + 59) = v29;
  v93 = 47;
  if ( (v2 & 2) != 0 )
  {
    v2 &= ~2u;
    v81 = v2;
    _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::~basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(v87);
  }
  v93 = 39;
  if ( (v2 & 1) != 0 )
    _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::~basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(v83);
  sub_40F180(1063675494);
  (*(void (__thiscall **)(int))(*(_DWORD *)dword_70BE30 + 4))(dword_70BE30);
  (*(void (__thiscall **)(int, int, int))(*(_DWORD *)dword_70BE30 + 4))(dword_70BE30, 1, 1);
  (*(void (__thiscall **)(int, int, int))(*(_DWORD *)dword_70BE30 + 4))(dword_70BE30, 2, 1);
  (*(void (__thiscall **)(int, int, int))(*(_DWORD *)dword_70BE30 + 4))(dword_70BE30, 3, 1);
  (*(void (__thiscall **)(int, int, int))(*(_DWORD *)dword_70BE30 + 4))(dword_70BE30, 4, 1);
  (*(void (__thiscall **)(int, int, int))(*(_DWORD *)dword_70BE30 + 4))(dword_70BE30, 5, 1);
  (*(void (__thiscall **)(int, int, int))(*(_DWORD *)dword_70BE30 + 4))(dword_70BE30, 6, 1);
  (*(void (__thiscall **)(int, int, int))(*(_DWORD *)dword_70BE30 + 4))(dword_70BE30, 7, 1);
  sub_40F180(1065353216);
  v31 = _STL::allocator<char>::allocator<char>(&v90);
  LOBYTE(v93) = 49;
  _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(
    v83,
    "ld_loadlevelobj",
    v31);
  LOBYTE(v93) = 50;
  v32 = sub_5230E0(v87, v83);
  LOBYTE(v93) = 51;
  sub_40F1D0(v32, v80);
  LOBYTE(v93) = 50;
  _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::~basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(v87);
  LOBYTE(v93) = 49;
  _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::~basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(v83);
  LOBYTE(v93) = 39;
  _STL::allocator<char>::~allocator<char>(&v90);
  sub_40F1A0(qword_70C0C0, HIDWORD(qword_70C0C0));
  sub_40F180(0);
  (*(void (__thiscall **)(_DWORD *, _BYTE *, _DWORD *))(*this + 24))(this, v79, this + 1);
  sub_431620(nullptr, 1);
  sub_41E3F0(v56);
  sub_40F180(1065353216);
  if ( sub_48F550("system.video.lightmaps") != 0 )
  {
    v33 = _STL::allocator<char>::allocator<char>(&v90);
    LOBYTE(v93) = 52;
    _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(
      v83,
      "ld_loadlevellght",
      v33);
    LOBYTE(v93) = 53;
    v34 = sub_5230E0(v87, v83);
    LOBYTE(v93) = 54;
    sub_40F1D0(v34, v80);
    LOBYTE(v93) = 53;
    _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::~basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(v87);
    LOBYTE(v93) = 52;
    _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::~basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(v83);
    LOBYTE(v93) = 39;
    _STL::allocator<char>::~allocator<char>(&v90);
    sub_40F1A0(qword_70C0C8, HIDWORD(qword_70C0C8));
    sub_40F180(0);
    _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::operator=(this + 4, &off_68327C);
    v35 = _STL::allocator<char>::allocator<char>(&v88);
    LOBYTE(v93) = 55;
    _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(
      v87,
      "lightmap",
      v35);
    LOBYTE(v93) = 56;
    v36 = _STL::allocator<char>::allocator<char>(&v90);
    LOBYTE(v93) = 57;
    _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(
      v83,
      "general",
      v36);
    LOBYTE(v93) = 58;
    sub_411860(v62, v83);
    LOBYTE(v93) = 59;
    sub_411720(v68, v87);
    LOBYTE(v93) = 61;
    if ( v63 != 0 )
      sub_411DA0();
    LOBYTE(v93) = 62;
    _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::~basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(v83);
    LOBYTE(v93) = 63;
    _STL::allocator<char>::~allocator<char>(&v90);
    LOBYTE(v93) = 64;
    _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::~basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(v87);
    LOBYTE(v93) = 65;
    _STL::allocator<char>::~allocator<char>(&v88);
    v53 = *(_DWORD *)(*(_DWORD *)sub_411640(v76) + 248);
    LOBYTE(v93) = 66;
    sub_41E040(v53);
    LOBYTE(v93) = 65;
    if ( v77 != 0 )
      sub_411DA0();
    sub_40F180(1065353216);
    LOBYTE(v93) = 39;
    if ( v69 != 0 )
      sub_411DA0();
  }
  v37 = _STL::allocator<char>::allocator<char>(&v88);
  LOBYTE(v93) = 67;
  _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(
    v87,
    "ld_loadleveleff",
    v37);
  LOBYTE(v93) = 68;
  v38 = sub_5230E0(v83, v87);
  LOBYTE(v93) = 69;
  sub_40F1D0(v38, v80);
  LOBYTE(v93) = 68;
  _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::~basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(v83);
  LOBYTE(v93) = 67;
  _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::~basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(v87);
  LOBYTE(v93) = 39;
  _STL::allocator<char>::~allocator<char>(&v88);
  sub_40F1A0(qword_70C0E0, HIDWORD(qword_70C0E0));
  sub_40F180(0);
  sub_41E660(this, (int)v79);
  sub_40F180(1065353216);
  v39 = _STL::allocator<char>::allocator<char>(&v90);
  LOBYTE(v93) = 70;
  _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(
    v87,
    "ld_loadlevelsound",
    v39);
  LOBYTE(v93) = 71;
  v40 = sub_5230E0(v83, v87);
  LOBYTE(v93) = 72;
  sub_40F1D0(v40, v80);
  LOBYTE(v93) = 71;
  _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::~basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(v83);
  LOBYTE(v93) = 70;
  _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::~basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(v87);
  LOBYTE(v93) = 39;
  _STL::allocator<char>::~allocator<char>(&v90);
  sub_40F1A0(qword_70C0D8, HIDWORD(qword_70C0D8));
  sub_40F180(0);
  sub_41FED0(v79);
  sub_40F180(1065353216);
  v41 = _STL::allocator<char>::allocator<char>(&v84);
  LOBYTE(v93) = 73;
  _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(
    v87,
    "ld_loadlevelend",
    v41);
  LOBYTE(v93) = 74;
  v42 = sub_5230E0(v83, v87);
  LOBYTE(v93) = 75;
  sub_40F1D0(v42, v80);
  LOBYTE(v93) = 74;
  _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::~basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(v83);
  LOBYTE(v93) = 73;
  _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::~basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(v87);
  LOBYTE(v93) = 39;
  _STL::allocator<char>::~allocator<char>(&v84);
  sub_40F1A0(qword_70C0E0, HIDWORD(qword_70C0E0));
  sub_40F180(0);
  sub_416DE0(this + 25, this + 22, this + 32);
  sub_40F180(1053609165);
  sub_418000(v57);
  sub_41DB40(v58);
  sub_40F180(1065353216);
  sub_419CE0((byte_70C048 != 0) + 1);
  LOBYTE(v93) = 37;
  _STL::basic_ostringstream<char,_STL::char_traits<char>,_STL::allocator<char>>::`vbase destructor'(v92);
  LOBYTE(v93) = 26;
  if ( v67 != 0 )
    sub_411DA0();
  LOBYTE(v93) = 13;
  sub_410A10(v59);
  LOBYTE(v93) = 12;
  _STL::basic_istream<char,_STL::char_traits<char>>::`vbase destructor'(v60);
  LOBYTE(v93) = 6;
  _STL::basic_streambuf<char,_STL::char_traits<char>>::~basic_streambuf<char,_STL::char_traits<char>>(v61);
  LOBYTE(v93) = 76;
  v43 = _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::c_str(v72);
  sub_4AB860(v43);
  LOBYTE(v93) = 4;
  _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::~basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(v72);
  LOBYTE(v93) = 3;
  _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::~basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(v80);
  v93 = -1;
  return _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::~basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(v74);
}
