// sub_4047B0 @ 0x4047b0   reasons: ['ea:0x4047b0']
char __thiscall sub_4047B0(_DWORD *dwNewLong, LPCSTR lpTemplateName, HWND hWndParent, HINSTANCE hInstance)
{
  HWND DialogParamA; // eax

  DialogParamA = CreateDialogParamA(hInstance, lpTemplateName, hWndParent, DialogFunc, (LPARAM)dwNewLong);
  *(dwNewLong + 1) = DialogParamA;
  if ( DialogParamA == nullptr )
    return 0;
  *(dwNewLong + 2) = hWndParent;
  SetWindowLongA(DialogParamA, -21, (LONG)dwNewLong);
  return 1;
}

