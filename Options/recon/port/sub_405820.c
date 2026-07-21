// sub_405820 @ 0x405820   reasons: ['ea:0x405820']
int __thiscall sub_405820(void *this, __int16 a2, int a3)
{
  SHELLEXECUTEINFOA pExecInfo; // [esp+4h] [ebp-144h] BYREF
  CHAR Buffer[260]; // [esp+40h] [ebp-108h] BYREF

  switch ( a2 )
  {
    case 1:
      sub_406380(1);
      goto LABEL_6;
    case 2:
LABEL_6:
      (*(void (__thiscall **)(void *))(*(_DWORD *)this + 8))(this);
      return 0;
    case 3:
      sub_406380(1);
      CoInitializeEx(nullptr, 6u);
      GetCurrentDirectoryA(0x104u, Buffer);
      memset(&pExecInfo.fMask, 0, 0x38u);
      pExecInfo.lpDirectory = Buffer;
      pExecInfo.cbSize = 60;
      pExecInfo.fMask = 64;
      pExecInfo.hwnd = nullptr;
      pExecInfo.lpVerb = nullptr;
      pExecInfo.lpFile = "kdgame.exe";
      pExecInfo.lpParameters = nullptr;
      pExecInfo.nShow = 5;
      pExecInfo.hInstApp = nullptr;
      ShellExecuteExA(&pExecInfo);
      goto LABEL_6;
    default:
      break;
  }
  return 0;
}

