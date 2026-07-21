// start @ 0x40aac6
int __usercall start@<eax>(int a1@<ebp>)
{
  int ShowWindowMode; // ebx
  PVOID StackBase; // edx
  int v3; // edi
  signed __int32 v4; // eax
  int result; // eax
  char *v6; // esi
  int v7; // edi
  unsigned __int8 v8; // cl
  int v9; // [esp-38h] [ebp-38h]
  int v10; // [esp-34h] [ebp-34h]
  int v11; // [esp-30h] [ebp-30h]
  int v12; // [esp-2Ch] [ebp-2Ch]
  int v13; // [esp-28h] [ebp-28h]
  int v14; // [esp-24h] [ebp-24h]
  int v15; // [esp-20h] [ebp-20h]
  int v16; // [esp-1Ch] [ebp-1Ch]
  int v17; // [esp-18h] [ebp-18h]
  int v18; // [esp-14h] [ebp-14h]
  int v19; // [esp-10h] [ebp-10h]
  int v20; // [esp-Ch] [ebp-Ch]

  sub_40B0E1();
  *(_DWORD *)(a1 - 32) = 0;
  ShowWindowMode = (unsigned __int16)_crtGetShowWindowMode(
                                       v9,
                                       v10,
                                       v11,
                                       v12,
                                       v13,
                                       v14,
                                       v15,
                                       v16,
                                       v17,
                                       v18,
                                       v19,
                                       v20,
                                       stru_40EE48,
                                       20);
  *(_DWORD *)(a1 - 4) = 0;
  StackBase = NtCurrentTeb()->NtTib.StackBase;
  v3 = 0;
  while ( 1 )
  {
    v4 = _InterlockedCompareExchange(&dword_411638, (signed __int32)StackBase, 0);
    if ( v4 == 0 )
      break;
    if ( (PVOID)v4 == StackBase )
    {
      v3 = 1;
      break;
    }
  }
  if ( dword_41163C == 1 )
  {
    amsg_exit(31);
  }
  else if ( dword_41163C != 0 )
  {
    dword_4112E8 = 1;
  }
  else
  {
    dword_41163C = 1;
    if ( initterm_e((_PIFV *)&First, (_PIFV *)&Last) != 0 )
    {
      *(_DWORD *)(a1 - 4) = -2;
      return 255;
    }
  }
  if ( dword_41163C == 1 )
  {
    initterm((_PVFV *)&dword_40D228, (_PVFV *)&dword_40D250);
    dword_41163C = 2;
  }
  if ( v3 == 0 )
    _InterlockedExchange(&dword_411638, 0);
  if ( dword_411640 != nullptr && sub_40AFF0(&dword_411640) != 0 )
    dword_411640(0, 2, 0);
  v6 = acmdln;
  *(_DWORD *)(a1 - 28) = acmdln;
  v7 = *(_DWORD *)(a1 - 32);
  while ( 1 )
  {
    v8 = *v6;
    if ( (unsigned __int8)*v6 <= 0x20u && (v8 == 0 || v7 == 0) )
      break;
    if ( v8 == 34 )
    {
      v7 = v7 == 0;
      *(_DWORD *)(a1 - 32) = v7;
    }
    if ( ismbblead(v8) != 0 )
      *(_DWORD *)(a1 - 28) = ++v6;
    *(_DWORD *)(a1 - 28) = ++v6;
  }
  while ( *v6 != 0 && (unsigned __int8)*v6 <= 0x20u )
    *(_DWORD *)(a1 - 28) = ++v6;
  result = sub_40A6E0((HINSTANCE)0x400000, 0, (int)v6, ShowWindowMode);
  dword_4112E4 = result;
  if ( dword_4112FC == 0 )
    exit(result);
  if ( dword_4112E8 == 0 )
  {
    cexit();
    result = dword_4112E4;
  }
  *(_DWORD *)(a1 - 4) = -2;
  return result;
}

