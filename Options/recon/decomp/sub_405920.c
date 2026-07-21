// sub_405920 @ 0x405920
int __thiscall sub_405920(int this, int a2, int a3)
{
  HWND DlgItem; // eax
  HMODULE ModuleHandleA; // eax
  HMODULE v6; // eax
  HMODULE v7; // eax
  HMODULE v8; // eax
  HWND v10; // [esp-10h] [ebp-50h]
  HWND v11; // [esp-10h] [ebp-50h]
  HWND v12; // [esp-10h] [ebp-50h]
  HWND v13; // [esp-8h] [ebp-48h]
  LPARAM lParam[3]; // [esp+Ch] [ebp-34h] BYREF
  void *v15; // [esp+18h] [ebp-28h]
  struct tagRECT Rect; // [esp+2Ch] [ebp-14h] BYREF

  v13 = *(HWND *)(this + 4);
  lParam[0] = 1;
  DlgItem = GetDlgItem(v13, 1003);
  *(_DWORD *)(this + 12) = DlgItem;
  v15 = &unk_40D4C0;
  SendMessageA(DlgItem, 0x1307u, 0, (LPARAM)lParam);
  v10 = *(HWND *)(this + 12);
  v15 = &unk_40D4C8;
  SendMessageA(v10, 0x1307u, 1u, (LPARAM)lParam);
  v11 = *(HWND *)(this + 12);
  v15 = &unk_40D4D4;
  SendMessageA(v11, 0x1307u, 2u, (LPARAM)lParam);
  v12 = *(HWND *)(this + 12);
  v15 = &unk_40D4DC;
  SendMessageA(v12, 0x1307u, 3u, (LPARAM)lParam);
  ModuleHandleA = GetModuleHandleA(nullptr);
  sub_4047B0((_DWORD *)(this + 16), (LPCSTR)0x66, *(HWND *)(this + 12), ModuleHandleA);
  v6 = GetModuleHandleA(nullptr);
  sub_4047B0((_DWORD *)(this + 96), (LPCSTR)0x67, *(HWND *)(this + 12), v6);
  v7 = GetModuleHandleA(nullptr);
  sub_4047B0((_DWORD *)(this + 148), (LPCSTR)0x6D, *(HWND *)(this + 12), v7);
  v8 = GetModuleHandleA(nullptr);
  sub_4047B0((_DWORD *)(this + 112), (LPCSTR)0x6C, *(HWND *)(this + 12), v8);
  GetClientRect(*(HWND *)(this + 20), &Rect);
  SendMessageA(*(HWND *)(this + 12), 0x1328u, 0, (LPARAM)&Rect);
  MoveWindow(*(HWND *)(this + 20), Rect.left, Rect.top, Rect.right - Rect.left, Rect.bottom - Rect.top, false);
  GetClientRect(*(HWND *)(this + 100), &Rect);
  SendMessageA(*(HWND *)(this + 12), 0x1328u, 0, (LPARAM)&Rect);
  MoveWindow(*(HWND *)(this + 100), Rect.left, Rect.top, Rect.right - Rect.left, Rect.bottom - Rect.top, false);
  GetClientRect(*(HWND *)(this + 152), &Rect);
  SendMessageA(*(HWND *)(this + 12), 0x1328u, 0, (LPARAM)&Rect);
  MoveWindow(*(HWND *)(this + 152), Rect.left, Rect.top, Rect.right - Rect.left, Rect.bottom - Rect.top, false);
  GetClientRect(*(HWND *)(this + 116), &Rect);
  SendMessageA(*(HWND *)(this + 12), 0x1328u, 0, (LPARAM)&Rect);
  MoveWindow(*(HWND *)(this + 116), Rect.left, Rect.top, Rect.right - Rect.left, Rect.bottom - Rect.top, false);
  sub_406A50();
  sub_407C20();
  sub_404140();
  sub_40A0B0(this + 16);
  sub_405660(this + 96);
  sub_405300(this + 148);
  sub_408380();
  return 1;
}

