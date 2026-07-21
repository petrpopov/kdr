// core/config.hpp — reconstructed settings store for Options (platform-free C++17).
#pragma once

#include <map>
#include <string>

namespace options {

/// @brief Faithful settings store: three typed dictionaries (int/float/string),
///        keyed by a dotted name, persisted to system.cfg as `name "value"` lines.
/// @note Reimpl of the config object built by sub_407C20 (DefaultConfig),
///       sub_406380 (Save), sub_404B40/404C30 (Load).
class Config {
public:
    /// @brief Register every variable with its type and default value.
    /// @note Reimpl of sub_407C20 @ 0x407C20.
    void loadDefaults();

    /// @brief Parse `name "value"` lines, routing each key to the owning typed map.
    /// @return false if the file could not be opened.
    bool load(const std::string& path);

    /// @brief Write ints (`%s "%d"`), then floats (`%s "%f"`), then strings (`%s "%s"`).
    /// @note Order mirrors sub_406380 @ 0x406380.
    bool save(const std::string& path) const;

    int         getInt  (const char* key, int   def = 0)    const;
    float       getFloat(const char* key, float def = 0.f)  const;
    std::string getStr  (const char* key, const char* def = "") const;

    void setInt  (const char* key, int v);                  ///< @note sub_406D90
    void setFloat(const char* key, float v);                ///< @note sub_406F50
    void setStr  (const char* key, const std::string& v);   ///< @note sub_406BC0

    bool hasInt  (const std::string& key) const { return ints_.count(key)   != 0; }
    bool hasFloat(const std::string& key) const { return floats_.count(key) != 0; }
    bool hasStr  (const std::string& key) const { return strs_.count(key)   != 0; }

private:
    std::map<std::string, int>         ints_;
    std::map<std::string, float>       floats_;
    std::map<std::string, std::string> strs_;
};

}  // namespace options
