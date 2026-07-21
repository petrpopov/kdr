// win32/main_dialog.hpp — the Options main dialog (tab host + page lifecycle).
#pragma once

#include <windows.h>

#include "win32/app_context.hpp"

namespace options::win32 {

/// @brief Run the modal Options dialog. @return the DialogBox result.
INT_PTR runOptionsDialog(AppContext& app);

}  // namespace options::win32
