// config.h — reconstructed settings store for Options.exe
//
// Faithful to the original: three typed dictionaries (int / float / string),
// keyed by a dotted name. Persisted to "system.cfg" as lines `name "value"`.
// See sub_407C20 (DefaultConfig), sub_406380 (Save), sub_404B40/404C30 (Load).
#pragma once

#include <map>
#include <string>

class Config {
public:
    // sub_407C20: register every variable with its type and default value.
    void loadDefaults();

    // Load "name \"value\"" lines, routing each key to the map that owns it.
    bool load(const std::string& path);
    // sub_406380 order: ints (%s "%d"), floats (%s "%f"), strings (%s "%s").
    bool save(const std::string& path) const;

    int         getInt  (const char* k, int   def = 0)   const;
    float       getFloat(const char* k, float def = 0.f) const;
    std::string getStr  (const char* k, const char* def = "") const;

    void setInt  (const char* k, int v);          // sub_406D90
    void setFloat(const char* k, float v);        // sub_406F50
    void setStr  (const char* k, const std::string& v);  // sub_406BC0

    bool hasInt  (const std::string& k) const { return ints_.count(k)   != 0; }
    bool hasFloat(const std::string& k) const { return floats_.count(k) != 0; }
    bool hasStr  (const std::string& k) const { return strs_.count(k)   != 0; }

private:
    std::map<std::string, int>         ints_;
    std::map<std::string, float>       floats_;
    std::map<std::string, std::string> strs_;
};
