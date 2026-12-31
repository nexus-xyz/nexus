// Node's recursive copy and cp -cR both visit every package separately.
#include <sys/clonefile.h>

int main(int argc, char **argv) {
    return argc != 3 || clonefile(argv[1], argv[2], 0) != 0;
}
