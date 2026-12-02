// Runs the production SAF adapter against deterministic Android provider doubles.
// It does not claim a system picker, URI grant or real-provider runtime result.
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { spawnSync } from 'node:child_process';

const project = fileURLToPath(new URL('../', import.meta.url));
const work = path.join(project, 'build/host-policy/document-tree');
const fixtures = {
  'android/content/Intent.java': `package android.content; public class Intent { public static final int FLAG_GRANT_READ_URI_PERMISSION=1; }`,
  'android/os/CancellationSignal.java': `package android.os; public final class CancellationSignal { private boolean canceled;public boolean isCanceled(){return canceled;} public void cancel(){canceled=true;} }`,
  'android/os/OperationCanceledException.java': `package android.os; public final class OperationCanceledException extends RuntimeException {}`,
  'android/content/res/AssetFileDescriptor.java': `package android.content.res; import java.io.*; import android.content.ContentResolver;
    public final class AssetFileDescriptor implements AutoCloseable { private final ContentResolver owner; public AssetFileDescriptor(ContentResolver owner){this.owner=owner;}
      public InputStream createInputStream()throws IOException {return new ByteArrayInputStream(new byte[]{1}){public void close()throws IOException{owner.streamCloses++;super.close();}};}
      public void close(){owner.streamCloses++;}
    }`,
  'android/net/Uri.java': `package android.net; public final class Uri {
    public final String id; public Uri(String id){this.id=id;}
    public String getScheme(){return "content";} public String getAuthority(){return "synthetic.provider";}
    public String getQuery(){return null;} public String getFragment(){return null;}
  }`,
  'android/database/Cursor.java': `package android.database; public interface Cursor extends AutoCloseable {
    boolean moveToNext(); String getString(int column); boolean isNull(int column); long getLong(int column); void close();
  }`,
  'android/content/ContentResolver.java': `package android.content;
    import android.database.Cursor; import android.net.Uri; import java.io.*; import java.util.*;
    public class ContentResolver {
      public List<Object[]> rows=new ArrayList<>(); public String mode=""; public int opens,queries,closed,streamCloses; public android.os.CancellationSignal cancellation;
      public Cursor query(Uri uri,String[] columns,String a,String[] b,String c,android.os.CancellationSignal signal) {
        cancellation=signal;if(signal.isCanceled()||mode.equals("canceled"))throw new android.os.OperationCanceledException();
        queries++; if(mode.equals("permission"))throw new SecurityException();
        return new Cursor(){int at=-1; public boolean moveToNext(){return ++at<rows.size();}
          public String getString(int c){return (String)rows.get(at)[c];} public boolean isNull(int c){return rows.get(at)[c]==null;}
          public long getLong(int c){return (Long)rows.get(at)[c];} public void close(){closed++;}};
      }
      public android.content.res.AssetFileDescriptor openAssetFileDescriptor(Uri uri,String access,android.os.CancellationSignal signal)throws FileNotFoundException {
        if(!access.equals("r"))throw new AssertionError("source is read-only"); cancellation=signal;
        if(signal.isCanceled())throw new android.os.OperationCanceledException(); opens++;return new android.content.res.AssetFileDescriptor(this);
      }
    }`,
  'android/provider/DocumentsContract.java': `package android.provider;
    import android.content.ContentResolver; import android.net.Uri; import java.io.*;
    public final class DocumentsContract {
      public static boolean isTreeUri(Uri uri){return true;} public static String getTreeDocumentId(Uri uri){return uri.id;}
      public static Uri buildDocumentUriUsingTree(Uri tree,String id){return new Uri(id);}
      public static Uri buildChildDocumentsUriUsingTree(Uri tree,String id){return new Uri(id);}
      public static boolean isChildDocument(ContentResolver resolver,Uri root,Uri child)throws FileNotFoundException {
        if(resolver.mode.equals("unsupported"))throw new UnsupportedOperationException();
        if(resolver.mode.equals("denied"))throw new SecurityException();
        return !resolver.mode.equals("outside");
      }
      public static final class Document {
        public static final String COLUMN_DOCUMENT_ID="id",COLUMN_DISPLAY_NAME="name",COLUMN_MIME_TYPE="type",COLUMN_SIZE="size",MIME_TYPE_DIR="folder";
      }
    }`,
  'org/readmd/mobile/AndroidDocumentTreeHostCheck.java': `package org.readmd.mobile;
    import android.content.*;import android.net.Uri;import java.io.*;import java.util.*;
    public final class AndroidDocumentTreeHostCheck {
      private static int checks;
      private static void check(boolean value,String reason){if(!value)throw new AssertionError(reason);checks++;}
      private interface IO{void run()throws Exception;}
      private static void fails(IO work,String code)throws Exception {try{work.run();throw new AssertionError("accepted "+code);}catch(IOException error){check(code.equals(error.getMessage()),"expected "+code+", got "+error.getMessage());}}
      private static Object[] row(String id,String name){return new Object[]{id,name,"text/markdown",1L};}
      private static AndroidDocumentTree tree(ContentResolver resolver)throws Exception {return new AndroidDocumentTree(resolver,new Uri("root"),1,()->true);}
      public static void main(String[] args)throws Exception {
        ContentResolver provider=new ContentResolver();
        provider.rows.add(row("odd","unrelated:attachment"));provider.rows.add(row("long",String.join("",Collections.nCopies(181,"x"))));provider.rows.add(row("note","笔记.md"));
        AndroidDocumentTree adapter=tree(provider);
        List<DirectoryImport.Entry> listed=adapter.children("root");
        check(listed.size()==1&&listed.get(0).name.equals("笔记.md"),"unsupported unrelated names are ignored without rewriting supported names");
        check(provider.closed==1,"cursor is closed");
        try(InputStream in=adapter.open("note")){check(in.read()==1,"selected discovered child can be read");}
        fails(()->adapter.open("odd"),"directory_import_scope");
        fails(()->adapter.open("not-discovered"),"directory_import_scope");
        check(provider.opens==1,"ignored and forged child IDs are never opened");
        check(provider.streamCloses==1,"completed read stream has one close owner");
        fails(()->new AndroidDocumentTree(provider,new Uri("root"),0,()->true),"directory_import_permission");
        ContentResolver duplicate=new ContentResolver();duplicate.rows.add(row("one","odd:name"));duplicate.rows.add(row("two","odd:name"));
        fails(()->tree(duplicate).children("root"),"directory_import_ambiguous");
        duplicate.rows.clear();duplicate.rows.add(row("same","odd:name"));duplicate.rows.add(row("same","Note.md"));
        fails(()->tree(duplicate).children("root"),"directory_import_ambiguous");
        ContentResolver excessive=new ContentResolver();for(int i=0;i<=DirectoryImport.MAX_CHILDREN;i++)excessive.rows.add(row("id"+i,"odd:"+i));
        fails(()->tree(excessive).children("root"),"directory_import_budget");
        for(String mode:new String[]{"unsupported","outside","denied","permission"}) {
          ContentResolver broken=new ContentResolver();broken.mode=mode;broken.rows.add(row("note","Note.md"));
          fails(()->tree(broken).children("root"),mode.equals("unsupported")||mode.equals("outside")?"directory_import_membership_unverified":"directory_import_permission");
          check(broken.opens==0,"provider scope failure grants no read");
        }
        ContentResolver revoked=new ContentResolver();revoked.rows.add(row("note","Note.md"));AndroidDocumentTree prior=tree(revoked);prior.children("root");revoked.mode="outside";
        fails(()->prior.open("note"),"directory_import_membership_unverified");
        check(revoked.opens==0,"membership is checked again immediately before read");
        ContentResolver pending=new ContentResolver();pending.rows.add(row("note","Note.md"));AndroidDocumentTree held=tree(pending);held.children("root");
        InputStream stream=held.open("note");held.cancel();held.cancel();stream.close();
        check(pending.cancellation.isCanceled(),"system cancellation reaches query and open descriptor");
        check(pending.streamCloses==1,"cancel closes an active stream exactly once");
        fails(()->held.open("note"),"directory_import_cancelled");
        ContentResolver canceled=new ContentResolver();canceled.mode="canceled";
        fails(()->tree(canceled).children("root"),"directory_import_cancelled");
        fails(()->new AndroidDocumentTree(provider,new Uri("root"),1,()->false).children("root"),"directory_import_cancelled");
        System.out.println("PASS: "+checks+" document-tree adapter checks (host provider doubles; no Android SAF/device claim)");
      }
    }`,
};
const classes = path.join(work, 'classes'); fs.mkdirSync(classes, { recursive: true });
const sources = [];
for (const [relative, content] of Object.entries(fixtures)) {
  const target = path.join(work, relative); fs.mkdirSync(path.dirname(target), { recursive: true }); fs.writeFileSync(target, content); sources.push(target);
}
for (const name of ['DirectoryImport', 'AndroidDocumentTree', 'ImportStore', 'OriginRegistry']) sources.push(path.join(project, `src/org/readmd/mobile/${name}.java`));
for (const [command, args] of [['javac', ['-d', classes, ...sources]], ['java', ['-cp', classes, 'org.readmd.mobile.AndroidDocumentTreeHostCheck']]]) {
  const run = spawnSync(command, args, { encoding: 'utf8' });
  assert.equal(run.error, undefined); assert.equal(run.status, 0, run.stdout + run.stderr);
  if (run.stdout) process.stdout.write(run.stdout);
}
