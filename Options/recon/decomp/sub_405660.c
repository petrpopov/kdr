// sub_405660 @ 0x405660
LRESULT __thiscall sub_405660(HWND *this)
{
  LPARAM i; // esi
  float v4; // [esp+Ch] [ebp-4h]

  SendMessageA(*(this + 3), 0x407u, 0, 0);
  SendMessageA(*(this + 3), 0x408u, 0, 60);
  SendMessageA(*(this + 3), 0x415u, 0, 1);
  for ( i = 0; i < 60; i += 10 )
    SendMessageA(*(this + 3), 0x404u, 0, i);
  v4 = sub_4066C0("system.input.sensitivity");
  return SendMessageA(*(this + 3), 0x405u, 1u, (int)(float)((float)(v4 - 0.5) * 10.0));
}

