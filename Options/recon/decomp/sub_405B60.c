// sub_405B60 @ 0x405b60
int __thiscall sub_405B60(HWND *this, int a2, int a3)
{
  int v4; // eax
  int result; // eax

  if ( a2 != 1003 )
    return 0;
  v4 = *(_DWORD *)(a3 + 8);
  if ( v4 != -552 )
  {
    if ( v4 == -551 )
    {
      switch ( SendMessageA(*(this + 3), 0x130Bu, 0, 0) )
      {
        case 0:
          ShowWindow(*(this + 5), 1);
          result = 0;
          break;
        case 1:
          ShowWindow(*(this + 25), 1);
          result = 0;
          break;
        case 2:
          ShowWindow(*(this + 38), 1);
          result = 0;
          break;
        case 3:
          ShowWindow(*(this + 29), 1);
          result = 0;
          break;
        default:
          return 0;
      }
      return result;
    }
    return 0;
  }
  switch ( SendMessageA(*(this + 3), 0x130Bu, 0, 0) )
  {
    case 0:
      ShowWindow(*(this + 5), 0);
      result = 0;
      break;
    case 1:
      ShowWindow(*(this + 25), 0);
      result = 0;
      break;
    case 2:
      ShowWindow(*(this + 38), 0);
      return 0;
    case 3:
      ShowWindow(*(this + 29), 0);
      result = 0;
      break;
    default:
      return 0;
  }
  return result;
}

