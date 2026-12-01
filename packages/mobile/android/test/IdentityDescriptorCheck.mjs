// Executes the production identity reader against deterministic Android system
// doubles. This checks ownership/error paths, not Android kernel fd behavior.
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { spawnSync } from 'node:child_process';

const project = fileURLToPath(new URL('../', import.meta.url));
const work = path.join(project, 'build/host-policy/identity-descriptor');
const fixtures = {
  'android/system/ErrnoException.java': `package android.system;
public class ErrnoException extends Exception { public ErrnoException(String action,int code){super(action+code);} }`,
  'android/system/OsConstants.java': `package android.system;
public final class OsConstants { public static final int O_RDONLY=1,O_NOFOLLOW=2,O_CLOEXEC=4;
public static boolean S_ISREG(int mode){return mode==1;} }`,
  'android/system/StructStat.java': `package android.system;
public final class StructStat { public long st_dev=1,st_ino=2,st_size=3,st_nlink=1; public int st_mode=1;
public Time st_ctim=new Time(),st_mtim=new Time(); public static final class Time { public long tv_sec=3,tv_nsec=4; } }`,
  'android/system/Os.java': `package android.system;
import java.io.*; import java.util.Arrays;
public final class Os {
 public static String failure=""; public static int opens,closes,live,stats; public static long length,size,position;
 private static FileDescriptor owned;
 public static void reset(String mode){failure=mode;opens=closes=live=stats=0;length=size=3;position=0;}
 public static FileDescriptor open(String path,int flags,int mode)throws ErrnoException {
  opens++; if(flags!=7||mode!=0)throw new AssertionError("read-only/no-follow/close-on-exec flags");
  if(failure.equals("open"))throw new ErrnoException("open",5);
  owned=new FileDescriptor(); live++; return owned;
 }
 private static void held(FileDescriptor fd){if(fd!=owned||live!=1)throw new AssertionError("unowned or closed descriptor");}
 private static StructStat stat(){StructStat s=new StructStat();s.st_size=size;
  if(failure.equals("mode"))s.st_mode=0;if(failure.equals("links"))s.st_nlink=2;return s;}
 public static StructStat fstat(FileDescriptor fd)throws ErrnoException {
  held(fd);stats++;if(failure.equals("fstat"+stats))throw new ErrnoException("fstat",5);
  StructStat s=stat();if(failure.equals("changed-fd")&&stats>1)s.st_ino++;return s;
 }
 public static StructStat lstat(String path)throws ErrnoException {
  if(failure.equals("lstat"))throw new ErrnoException("lstat",5);
  StructStat s=stat();if(failure.equals("changed-path"))s.st_ino++;return s;
 }
 public static int read(FileDescriptor fd,byte[] bytes,int offset,int count)throws ErrnoException,InterruptedIOException {
  held(fd);if(failure.equals("read"))throw new ErrnoException("read",5);
  if(failure.equals("interrupt"))throw new InterruptedIOException("read interrupted");
  if(failure.equals("runtime"))throw new IllegalStateException("unexpected read failure");
  if(position==length)return 0;int n=(int)Math.min(count,length-position);
  Arrays.fill(bytes,offset,offset+n,(byte)'a');position+=n;return n;
 }
 public static void close(FileDescriptor fd)throws ErrnoException {
  held(fd);closes++;live--;if(failure.equals("close"))throw new ErrnoException("close",5);
 }
}`,
  'org/readmd/mobile/AndroidIdentityDescriptorCheck.java': `package org.readmd.mobile;
import android.system.Os; import java.io.*; import java.nio.file.Paths;
public final class AndroidIdentityDescriptorCheck {
 private static int checks;
 private static void check(boolean value,String why){if(!value)throw new AssertionError(why);checks++;}
 private static String invoke()throws IOException{return AndroidOriginIdentity.snapshot(Paths.get("/synthetic/private/copy.md"));}
 private static void scenario(String mode)throws Exception {
  Os.reset(mode);if(mode.equals("oversize"))Os.size=ImportStore.MAX_BYTES+1;
  if(mode.equals("budget")){Os.size=ImportStore.MAX_BYTES;Os.length=Os.size+1;}
  if(mode.equals("short"))Os.size=4;
  Throwable failure=null;String value=null;try{value=invoke();}catch(Throwable error){failure=error;}
  check(mode.equals("") ? failure==null : failure!=null,"expected outcome: "+mode);
  check(Os.opens==1&&Os.closes==(mode.equals("open")?0:1)&&Os.live==0,"one owner closes exactly once: "+mode);
  if(mode.equals(""))check(value.endsWith("9834876dcfb05cb167a5c24953eba58c4ac89b1adf57f28f2f9d09af107ee8f0"),"direct read hashes full bytes and zero is EOF");
  if(mode.equals("interrupt"))check(failure instanceof InterruptedIOException,"interruption propagated after cleanup");
  if(mode.equals("runtime"))check(failure instanceof IllegalStateException,"runtime failure propagated after cleanup");
  if(mode.equals("close"))check(failure instanceof IOException,"close failure is unconfirmed, without retry");
 }
 public static void main(String[] args)throws Exception {
  for(String mode:new String[]{"","open","fstat1","mode","links","oversize","read","interrupt","runtime","budget","short","fstat2","changed-fd","lstat","changed-path","close"})scenario(mode);
  Os.reset("");for(int i=0;i<1000;i++){Os.position=0;invoke();}
  check(Os.opens==1000&&Os.closes==1000&&Os.live==0,"repeated origin queries never accumulate owned descriptors");
  System.out.println("PASS: "+checks+" identity descriptor ownership checks (host Android system doubles; no device claim)");
 }
}`,
};
for (const [relative, content] of Object.entries(fixtures)) {
  const target = path.join(work, relative); fs.mkdirSync(path.dirname(target), { recursive: true }); fs.writeFileSync(target, content);
}
const classes = path.join(work, 'classes'); fs.mkdirSync(classes, { recursive: true });
const sources = Object.keys(fixtures).map(relative => path.join(work, relative));
for (const name of ['AndroidOriginIdentity', 'ImportStore', 'OriginRegistry']) sources.push(path.join(project, `src/org/readmd/mobile/${name}.java`));
for (const [command, args] of [['javac', ['-d', classes, ...sources]], ['java', ['-cp', classes, 'org.readmd.mobile.AndroidIdentityDescriptorCheck']]]) {
  const run = spawnSync(command, args, { encoding: 'utf8' });
  assert.equal(run.error, undefined); assert.equal(run.status, 0, run.stdout + run.stderr);
  if (run.stdout) process.stdout.write(run.stdout);
}
