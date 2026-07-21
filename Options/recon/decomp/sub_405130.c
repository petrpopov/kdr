// sub_405130 @ 0x405130
int __thiscall sub_405130(int this, int a2, int a3)
{
  HWND DlgItem; // eax
  HWND v5; // eax
  HWND v6; // eax
  HWND v7; // eax
  HWND v8; // eax
  HWND v9; // eax
  HWND v10; // eax
  HWND v11; // eax
  HWND v12; // eax
  HWND v13; // eax
  HWND v14; // eax
  HWND v16; // [esp-8h] [ebp-10h]
  HWND v17; // [esp-8h] [ebp-10h]
  HWND v18; // [esp-8h] [ebp-10h]
  HWND v19; // [esp-8h] [ebp-10h]
  HWND v20; // [esp-8h] [ebp-10h]
  HWND v21; // [esp-8h] [ebp-10h]
  HWND v22; // [esp-8h] [ebp-10h]
  HWND v23; // [esp-8h] [ebp-10h]
  HWND v24; // [esp-8h] [ebp-10h]
  HWND v25; // [esp-8h] [ebp-10h]

  DlgItem = GetDlgItem(*(HWND *)(this + 4), 1015);
  v16 = *(HWND *)(this + 4);
  *(_DWORD *)(this + 12) = DlgItem;
  v5 = GetDlgItem(v16, 1016);
  v17 = *(HWND *)(this + 4);
  *(_DWORD *)(this + 16) = v5;
  v6 = GetDlgItem(v17, 1020);
  v18 = *(HWND *)(this + 4);
  *(_DWORD *)(this + 20) = v6;
  v7 = GetDlgItem(v18, 1021);
  v19 = *(HWND *)(this + 4);
  *(_DWORD *)(this + 24) = v7;
  v8 = GetDlgItem(v19, 1022);
  v20 = *(HWND *)(this + 4);
  *(_DWORD *)(this + 28) = v8;
  v9 = GetDlgItem(v20, 1023);
  v21 = *(HWND *)(this + 4);
  *(_DWORD *)(this + 32) = v9;
  v10 = GetDlgItem(v21, 1013);
  v22 = *(HWND *)(this + 4);
  *(_DWORD *)(this + 36) = v10;
  v11 = GetDlgItem(v22, 1017);
  v23 = *(HWND *)(this + 4);
  *(_DWORD *)(this + 40) = v11;
  v12 = GetDlgItem(v23, 1014);
  v24 = *(HWND *)(this + 4);
  *(_DWORD *)(this + 44) = v12;
  v13 = GetDlgItem(v24, 1018);
  v25 = *(HWND *)(this + 4);
  *(_DWORD *)(this + 48) = v13;
  v14 = GetDlgItem(v25, 1019);
  *(_DWORD *)(this + 52) = v14;
  SendMessageA(v14, 0x143u, 0, (LPARAM)&unk_40D404);
  SendMessageA(*(HWND *)(this + 52), 0x143u, 0, (LPARAM)&unk_40D420);
  SendMessageA(*(HWND *)(this + 52), 0x143u, 0, (LPARAM)&unk_40D438);
  SendMessageA(*(HWND *)(this + 52), 0x143u, 0, (LPARAM)&unk_40D450);
  return 1;
}

