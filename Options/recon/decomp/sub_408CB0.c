// sub_408CB0 @ 0x408cb0
LRESULT __cdecl sub_408CB0(HWND hWnd)
{
  LRESULT v1; // eax

  v1 = SendMessageA(hWnd, 0x147u, 0, 0);
  if ( v1 == -1 )
    return -1;
  else
    return SendMessageA(hWnd, 0x150u, v1, 0);
}

