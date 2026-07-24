// sub_4ADFB0 @ 0x4adfb0   reasons: ["str:'CheckExistInstanceForPowerOfLaw'"]
_DWORD *__thiscall sub_4ADFB0(_DWORD *this)
{
  HANDLE MutexA; // eax
  int v3; // eax
  int v5; // [esp-8h] [ebp-38h]
  int v6; // [esp-4h] [ebp-34h]
  _DWORD pExceptionObject[3]; // [esp+8h] [ebp-28h] BYREF
  _BYTE v8[15]; // [esp+14h] [ebp-1Ch] BYREF
  char v9; // [esp+23h] [ebp-Dh] BYREF
  int v10; // [esp+2Ch] [ebp-4h]

  MutexA = CreateMutexA(nullptr, false, "CheckExistInstanceForPowerOfLaw");
  *this = MutexA;
  if ( MutexA == nullptr )
  {
    std::exception::exception((std::exception *)pExceptionObject);
    v10 = 0;
    pExceptionObject[0] = &mll::debug::exception::`vftable';
    v3 = _STL::allocator<char>::allocator<char>(&v9);
    LOBYTE(v10) = 1;
    _STL::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>::basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>(
      v8,
      "Unknown error occured: cannot create mutex object",
      v3);
    LOBYTE(v10) = 3;
    _STL::allocator<char>::~allocator<char>(&v9);
    sub_403B20(v5, v6);
    v10 = -1;
    pExceptionObject[0] = &CasusImprovisus::`vftable';
    CxxThrowException(pExceptionObject, (_ThrowInfo *)&_TI3_AVCasusImprovisus__);
  }
  return this;
}

