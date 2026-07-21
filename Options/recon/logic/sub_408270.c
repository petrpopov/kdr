// sub_408270 @ 0x408270   reasons: ["str:'game.mod'"]
int __thiscall sub_408270(int this, unsigned int a2, int a3)
{
  LRESULT v4; // eax
  int v5; // edi

  if ( HIWORD(a2) == 1 && (_WORD)a2 == 1024 )
  {
    v4 = SendMessageA(*(HWND *)(this + 24), 0x147u, 0, 0);
    if ( v4 != -1 )
    {
      v5 = 6 * v4;
      sub_406BC0("game.mod", *(_DWORD *)(*(_DWORD *)(this + 12) + 48 * v4));
      SetDlgItemTextA(*(HWND *)(this + 4), 1025, *(LPCSTR *)(*(_DWORD *)(this + 12) + 8 * v5 + 24));
      SetDlgItemTextA(*(HWND *)(this + 4), 1026, *(LPCSTR *)(*(_DWORD *)(this + 12) + 8 * v5 + 36));
    }
  }
  return 0;
}

