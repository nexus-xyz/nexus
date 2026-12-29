// footprints <pid of the browser process> <ms between looks>: the memory of each of its processes, as one line of JSON
// for each look. The kernel's own number, the one `footprint` prints, read without stopping the process: cheap enough
// to go on while a book scrolls. `most` is the largest that the kernel ever saw, between two looks too.
#include <libproc.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/resource.h>
#include <sys/sysctl.h>
#include <sys/time.h>
#include <unistd.h>

#define MOST 64
static struct { pid_t pid; char type[64]; } known[MOST];

static const char *type_of(pid_t pid) {
  for (int i = 0; i < MOST; i++) if (known[i].pid == pid) return known[i].type;
  static char args[262144];
  size_t size = sizeof args;
  int name[3] = {CTL_KERN, KERN_PROCARGS2, pid};
  if (sysctl(name, 3, args, &size, NULL, 0)) return NULL;
  char type[64] = "";
  char *program = args + sizeof(int);
  char *base = strrchr(program, '/');
  snprintf(type, sizeof type, "%s", base ? base + 1 : program);
  for (char *at = program; at < args + size; at += strlen(at) + 1) {
    if (!strncmp(at, "--type=", 7)) snprintf(type, sizeof type, "%s", at + 7);
    if (!strncmp(at, "--utility-sub-type=", 19)) snprintf(type, sizeof type, "%s", at + 19);
  }
  for (int i = 0; i < MOST; i++) if (!known[i].pid) {
    known[i].pid = pid;
    strcpy(known[i].type, type);
    return known[i].type;
  }
  return NULL;
}

int main(int argc, char **argv) {
  if (argc != 3) return 2;
  pid_t parent = atoi(argv[1]);
  pid_t child[MOST];
  while (getppid() != 1) {
    struct timeval now;
    gettimeofday(&now, NULL);
    printf("{\"at\":%.1f,\"of\":[", now.tv_sec * 1e3 + now.tv_usec / 1e3);
    int count = proc_listchildpids(parent, child, sizeof child);
    int first = 1;
    for (int i = 0; i < count && i < MOST; i++) {
      struct rusage_info_v4 use;
      const char *type;
      if (child[i] == getpid() || !(type = type_of(child[i])) || proc_pid_rusage(child[i], RUSAGE_INFO_V4, (rusage_info_t *)&use)) continue;
      printf("%s[%d,\"%s\",%.2f,%.2f]", first ? "" : ",", child[i], type, use.ri_phys_footprint / 1048576.0, use.ri_lifetime_max_phys_footprint / 1048576.0);
      first = 0;
    }
    printf("]}\n");
    fflush(stdout);
    usleep(atoi(argv[2]) * 1000);
  }
}
