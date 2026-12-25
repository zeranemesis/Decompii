// Fait le travail d'archivage de Decompii dans un processus à part : archiver <libdecompii.so> <travail> <jeu>.
#include <dlfcn.h>
#include <stdio.h>

int main(int argc, char **argv) {
    void *lib = argc == 4 ? dlopen(argv[1], RTLD_NOW) : NULL;
    void (*work)(const char *, const char *) = lib ? (void (*)(const char *, const char *))dlsym(lib, "decompii_travail") : NULL;
    if (!work) {
        printf("@!%s\n", lib || argc != 4 ? "archiver" : dlerror());
        return 1;
    }
    work(argv[2], argv[3]);
    return 0;
}
