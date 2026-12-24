/* Oils edits its command line with GNU readline, which is under the GPL. libedit has
 * the same functions, but for these. Its own completion of file names stays: the one
 * of Oils depends on details of readline and repeats words with libedit. */
#pragma once
#include <editline/readline.h>

#define rl_attempted_completion_function depaper_no_completion
static rl_completion_func_t *depaper_no_completion;

static inline void rl_clear_history(void) { clear_history(); }
static inline void rl_callback_sigcleanup(void) {}
static inline void rl_list_funmap_names(void) {}
